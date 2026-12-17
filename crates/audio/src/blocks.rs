//! The apps whose voice chat the user wants blocked, and getting Windows to match.
//!
//! Windows only changes an app's routes while it's running and has used audio, so a change waits
//! until then: [`Blocks::apply`] makes whatever changes are possible now.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::{error, fmt};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::apps::{RunningApp, is_same_app, running_apps};
use crate::devices::{Device, Flow, Role, devices};
use crate::routes;

/// Virtual devices that Steam installs. Nothing is heard from them unless Steam is streaming.
const SILENT_PLAYBACK: &str = "Steam Streaming Speakers";
const SILENT_RECORDING: &str = "Steam Streaming Microphone";

const RULES_FILE: &str = "rules.json";
const APPLIED_FILE: &str = "blocks.json";
const SILENT_DEVICES_FILE: &str = "silent-devices.json";

/// The routes an app had before it was blocked, for each flow that's blocked.
type PreviousRoutes = BTreeMap<Flow, Option<String>>;

/// An app the user wants blocked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub exe: PathBuf,
    /// Whether to block its voice chat mic too, and not just what it plays.
    pub mic: bool,
}

impl Rule {
    fn flows(&self) -> &'static [Flow] {
        // Playback is what puts Bluetooth headphones in hands-free mode, so it's always blocked.
        if self.mic {
            &Flow::ALL
        } else {
            &[Flow::Playback]
        }
    }
}

/// A device the user chose to send blocked audio to, instead of Steam's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SilentDevice {
    pub id: String,
    /// For when it's missing, and Windows can't say.
    pub name: String,
}

/// How an app's rule, or the end of one, is going.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppStatus {
    pub exe: PathBuf,
    pub mic: bool,
    pub state: BlockState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockState {
    Blocked,
    /// Will be blocked once the app next uses audio.
    WaitingToBlock,
    /// No longer wanted blocked, but Windows still has it blocked until the app next uses audio.
    WaitingToUnblock,
    Failed(String),
}

#[derive(Debug)]
pub enum BlockError {
    /// Steam's device for this flow is missing, and the user hasn't chosen another.
    NoSilentDevice(Flow),
    /// The device the user chose, by name, is missing.
    SilentDeviceMissing(String),
    Storage(PathBuf, io::Error),
    Windows(windows::core::Error),
}

impl fmt::Display for BlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSilentDevice(flow) => {
                let name = silent_device_name(*flow);
                write!(
                    f,
                    "no \"{name}\" device, which Steam installs, to send audio to"
                )
            }
            Self::SilentDeviceMissing(name) => {
                write!(
                    f,
                    "\"{name}\", which blocked audio goes to, isn't connected"
                )
            }
            Self::Storage(file, error) => write!(f, "{}: {error}", file.display()),
            Self::Windows(error) => error.fmt(f),
        }
    }
}

impl error::Error for BlockError {}

impl From<windows::core::Error> for BlockError {
    fn from(error: windows::core::Error) -> Self {
        Self::Windows(error)
    }
}

/// Where the app and the command line both keep their [`Blocks`].
pub fn default_folder() -> Option<PathBuf> {
    let app_data = std::env::var_os("LOCALAPPDATA")?;
    Some(Path::new(&app_data).join("Windows Mic Router"))
}

/// The user's rules and what's been done about them, as saved in a folder. The folder stays
/// locked while this is open, so the app and the command line can't overwrite each other.
pub struct Blocks {
    folder: PathBuf,
    rules: Vec<Rule>,
    /// What Windows has blocked, by exe. It can have apps without a rule, which are waiting to be
    /// unblocked.
    applied: BTreeMap<PathBuf, PreviousRoutes>,
    /// The devices the user chose. Steam's are used for flows without one.
    silent_devices: BTreeMap<Flow, SilentDevice>,
    _lock: File,
}

impl Blocks {
    /// Opens the rules saved in `folder`, waiting for anything else that has them open.
    pub fn open(folder: &Path) -> Result<Self, BlockError> {
        let lock_file = folder.join("lock");
        let lock = || {
            fs::create_dir_all(folder)?;
            let lock = File::create(&lock_file)?;
            lock.lock()?;
            Ok(lock)
        };
        let lock = lock().map_err(|error| BlockError::Storage(lock_file.clone(), error))?;

        let applied: BTreeMap<PathBuf, PreviousRoutes> =
            read(&folder.join(APPLIED_FILE))?.unwrap_or_default();
        let rules = match read(&folder.join(RULES_FILE))? {
            Some(rules) => rules,
            // Versions before rules only saved what was blocked.
            None => applied
                .iter()
                .map(|(exe, previous)| Rule {
                    exe: exe.clone(),
                    mic: previous.contains_key(&Flow::Recording),
                })
                .collect(),
        };
        Ok(Self {
            folder: folder.to_owned(),
            rules,
            applied,
            silent_devices: read(&folder.join(SILENT_DEVICES_FILE))?.unwrap_or_default(),
            _lock: lock,
        })
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Adds a rule, replacing any the app already has. [`Self::apply`] puts it into effect.
    pub fn add_rule(&mut self, rule: Rule) -> Result<(), BlockError> {
        self.rules
            .retain(|other| !is_same_app(&other.exe, &rule.exe));
        self.rules.push(rule);
        self.save_rules()
    }

    /// Removes an app's rule. [`Self::apply`] puts it into effect.
    pub fn remove_rule(&mut self, exe: &Path) -> Result<(), BlockError> {
        self.rules.retain(|rule| !is_same_app(&rule.exe, exe));
        self.save_rules()
    }

    /// Removes every rule. [`Self::apply`] puts it into effect.
    pub fn remove_all_rules(&mut self) -> Result<(), BlockError> {
        self.rules.clear();
        self.save_rules()
    }

    /// The device the user chose to send blocked audio to, or `None` if it's Steam's.
    pub fn silent_device(&self, flow: Flow) -> Option<&SilentDevice> {
        self.silent_devices.get(&flow)
    }

    /// Chooses where blocked audio goes, or goes back to Steam's device. [`Self::apply`] moves
    /// apps that are already blocked.
    pub fn set_silent_device(
        &mut self,
        flow: Flow,
        device: Option<SilentDevice>,
    ) -> Result<(), BlockError> {
        match device {
            Some(device) => self.silent_devices.insert(flow, device),
            None => self.silent_devices.remove(&flow),
        };
        write(&self.folder.join(SILENT_DEVICES_FILE), &self.silent_devices)
    }

    /// Makes Windows match the rules as far as it can now, and says how each app stands.
    pub fn apply(&mut self) -> Result<Vec<AppStatus>, BlockError> {
        self.apply_to(&SystemAudio {
            devices: devices()?,
            chosen: self.silent_devices.clone(),
        })
    }

    fn apply_to(&mut self, audio: &impl Audio) -> Result<Vec<AppStatus>, BlockError> {
        let running = audio.running_apps()?;
        self.forget_replaced(&running)?;
        let mut results: Vec<(PathBuf, Result<Progress, BlockError>)> = Vec::new();
        for app in running {
            let flows = self
                .rules
                .iter()
                .find(|rule| is_same_app(&rule.exe, &app.exe))
                .map_or(&[] as &[Flow], Rule::flows);
            if !flows.is_empty() || self.applied.contains_key(&app.exe) {
                let result = self.apply_to_app(audio, &app, flows);
                results.push((app.exe, result));
            }
        }

        let mut statuses: Vec<AppStatus> = self
            .rules
            .iter()
            .map(|rule| AppStatus {
                exe: rule.exe.clone(),
                mic: rule.mic,
                state: rule_state(rule, &results),
            })
            .collect();
        for (exe, previous) in &self.applied {
            if self.rules.iter().any(|rule| is_same_app(&rule.exe, exe)) {
                continue;
            }
            let failure = results
                .iter()
                .find(|(result_exe, _)| result_exe == exe)
                .and_then(|(_, result)| result.as_ref().err());
            statuses.push(AppStatus {
                exe: exe.clone(),
                mic: previous.contains_key(&Flow::Recording),
                state: failure.map_or(BlockState::WaitingToUnblock, |error| {
                    BlockState::Failed(error.to_string())
                }),
            });
        }
        Ok(statuses)
    }

    /// Forgets old versions of apps that an update has replaced and deleted. They'll never run
    /// again, so they'd wait to be unblocked forever. The new version isn't blocked, since Windows
    /// keeps routes by path.
    fn forget_replaced(&mut self, running: &[RunningApp]) -> Result<(), BlockError> {
        let before = self.applied.len();
        self.applied.retain(|exe, _| {
            let replaced = running
                .iter()
                .any(|app| app.exe != *exe && is_same_app(&app.exe, exe));
            !replaced || exe.exists()
        });
        if self.applied.len() != before {
            self.save_applied()?;
        }
        Ok(())
    }

    /// Gets exactly `flows` of an app's voice chat blocked.
    fn apply_to_app(
        &mut self,
        audio: &impl Audio,
        app: &RunningApp,
        flows: &[Flow],
    ) -> Result<Progress, BlockError> {
        for flow in Flow::ALL {
            let Some(current) = audio.route(app, flow)? else {
                return Ok(Progress::NotUsingAudio);
            };
            if flows.contains(&flow) {
                let silent = audio.silent_route(flow)?;
                let is_silent = current
                    .as_ref()
                    .is_some_and(|current| current.eq_ignore_ascii_case(&silent));
                let previous = self.applied.entry(app.exe.clone()).or_default();
                if let Entry::Vacant(entry) = previous.entry(flow) {
                    // An app already on the silent device was blocked some other way, or the saved
                    // file was lost. Going back to that would leave it blocked, so it goes back to
                    // the default.
                    entry.insert(current.filter(|_| !is_silent));
                    // Saved before the change, so there's always a way back.
                    self.save_applied()?;
                }
                if !is_silent {
                    audio.set_route(app, flow, Some(&silent))?;
                }
            } else if let Some(previous) = self.applied.get(&app.exe)
                && let Some(route) = previous.get(&flow)
            {
                audio.set_route(app, flow, route.as_deref())?;
                // Only forgotten once it's been put back.
                if let Some(previous) = self.applied.get_mut(&app.exe) {
                    previous.remove(&flow);
                }
                self.applied.retain(|_, previous| !previous.is_empty());
                self.save_applied()?;
            }
        }
        Ok(Progress::Done)
    }

    fn save_rules(&self) -> Result<(), BlockError> {
        write(&self.folder.join(RULES_FILE), &self.rules)
    }

    fn save_applied(&self) -> Result<(), BlockError> {
        write(&self.folder.join(APPLIED_FILE), &self.applied)
    }
}

/// More than one version of an app can be running, so this is the state that most needs attention.
fn rule_state(rule: &Rule, results: &[(PathBuf, Result<Progress, BlockError>)]) -> BlockState {
    let results = || {
        results
            .iter()
            .filter(|(exe, _)| is_same_app(exe, &rule.exe))
            .map(|(_, result)| result)
    };
    if let Some(error) = results().find_map(|result| result.as_ref().err()) {
        BlockState::Failed(error.to_string())
    } else if results().count() > 0 && results().all(|result| matches!(result, Ok(Progress::Done)))
    {
        BlockState::Blocked
    } else {
        BlockState::WaitingToBlock
    }
}

enum Progress {
    Done,
    NotUsingAudio,
}

/// What [`Blocks`] needs from Windows, so tests can stand in for it.
trait Audio {
    fn running_apps(&self) -> Result<Vec<RunningApp>, BlockError>;
    fn silent_route(&self, flow: Flow) -> Result<String, BlockError>;
    /// The app's voice chat route: `None` if it hasn't used audio yet, and `Some(None)` if it
    /// uses the system's default.
    fn route(&self, app: &RunningApp, flow: Flow) -> Result<Option<Option<String>>, BlockError>;
    fn set_route(
        &self,
        app: &RunningApp,
        flow: Flow,
        route: Option<&str>,
    ) -> Result<(), BlockError>;
}

struct SystemAudio {
    devices: Vec<Device>,
    chosen: BTreeMap<Flow, SilentDevice>,
}

impl Audio for SystemAudio {
    fn running_apps(&self) -> Result<Vec<RunningApp>, BlockError> {
        Ok(running_apps()?)
    }

    fn silent_route(&self, flow: Flow) -> Result<String, BlockError> {
        let device = find_silent_device(&self.devices, flow, self.chosen.get(&flow))?;
        Ok(routes::interface_path(flow, &device.id))
    }

    fn route(&self, app: &RunningApp, flow: Flow) -> Result<Option<Option<String>>, BlockError> {
        match routes::route(app.process_ids[0], flow, Role::Communications) {
            Ok(route) => Ok(Some(route)),
            Err(error) if routes::is_not_using_audio(&error) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn set_route(
        &self,
        app: &RunningApp,
        flow: Flow,
        route: Option<&str>,
    ) -> Result<(), BlockError> {
        for &process_id in &app.process_ids {
            routes::set_route(process_id, flow, Role::Communications, route)?;
        }
        Ok(())
    }
}

fn silent_device_name(flow: Flow) -> &'static str {
    match flow {
        Flow::Playback => SILENT_PLAYBACK,
        Flow::Recording => SILENT_RECORDING,
    }
}

/// The device blocked audio goes to: the chosen one, or else Steam's.
pub fn find_silent_device<'a>(
    devices: &'a [Device],
    flow: Flow,
    chosen: Option<&SilentDevice>,
) -> Result<&'a Device, BlockError> {
    let mut devices = devices.iter().filter(|device| device.flow == flow);
    match chosen {
        Some(chosen) => devices
            .find(|device| device.id == chosen.id)
            .ok_or_else(|| BlockError::SilentDeviceMissing(chosen.name.clone())),
        None => devices
            .find(|device| device.name.contains(silent_device_name(flow)))
            .ok_or(BlockError::NoSilentDevice(flow)),
    }
}

/// `None` if the file doesn't exist.
fn read<T: DeserializeOwned>(file: &Path) -> Result<Option<T>, BlockError> {
    let result = match fs::read(file) {
        Ok(json) => serde_json::from_slice(&json).map(Some).map_err(Into::into),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    result.map_err(|error| BlockError::Storage(file.to_owned(), error))
}

fn write(file: &Path, value: &impl Serialize) -> Result<(), BlockError> {
    let write = || {
        // Replaced in one step, so a crash can't leave half a file.
        let partial = file.with_extension("json.tmp");
        fs::write(&partial, serde_json::to_vec_pretty(value)?)?;
        fs::rename(&partial, file)
    };
    write().map_err(|error| BlockError::Storage(file.to_owned(), error))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    const GAME: &str = r"C:\Games\game.exe";

    /// A folder that's deleted when the test ends.
    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "mic-router-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            Self(std::env::temp_dir().join(name))
        }

        fn open(&self) -> Blocks {
            Blocks::open(&self.0).unwrap()
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[derive(Default)]
    struct FakeAudio {
        running: RefCell<Vec<&'static str>>,
        routes: RefCell<BTreeMap<(PathBuf, Flow), String>>,
        not_using_audio: Cell<bool>,
        fails: Cell<bool>,
    }

    impl FakeAudio {
        fn running(apps: &[&'static str]) -> Self {
            Self {
                running: RefCell::new(apps.to_vec()),
                ..Self::default()
            }
        }

        fn add_route(&self, exe: &str, flow: Flow, route: &str) {
            let key = (exe.into(), flow);
            self.routes.borrow_mut().insert(key, route.to_owned());
        }

        fn route_of(&self, exe: &str, flow: Flow) -> Option<String> {
            self.routes.borrow().get(&(exe.into(), flow)).cloned()
        }
    }

    impl Audio for FakeAudio {
        fn running_apps(&self) -> Result<Vec<RunningApp>, BlockError> {
            let running = self.running.borrow();
            Ok(running
                .iter()
                .map(|exe| RunningApp {
                    exe: exe.into(),
                    process_ids: vec![1],
                })
                .collect())
        }

        fn silent_route(&self, flow: Flow) -> Result<String, BlockError> {
            Ok(format!("silent {flow:?}"))
        }

        fn route(
            &self,
            app: &RunningApp,
            flow: Flow,
        ) -> Result<Option<Option<String>>, BlockError> {
            if self.not_using_audio.get() {
                return Ok(None);
            }
            let key = (app.exe.clone(), flow);
            Ok(Some(self.routes.borrow().get(&key).cloned()))
        }

        fn set_route(
            &self,
            app: &RunningApp,
            flow: Flow,
            route: Option<&str>,
        ) -> Result<(), BlockError> {
            if self.fails.get() {
                return Err(BlockError::NoSilentDevice(flow));
            }
            let key = (app.exe.clone(), flow);
            match route {
                Some(route) => self.routes.borrow_mut().insert(key, route.to_owned()),
                None => self.routes.borrow_mut().remove(&key),
            };
            Ok(())
        }
    }

    fn rule(exe: &str, mic: bool) -> Rule {
        Rule {
            exe: exe.into(),
            mic,
        }
    }

    /// Applies the rules, and returns each app's state.
    fn apply(blocks: &mut Blocks, audio: &FakeAudio) -> Vec<BlockState> {
        let statuses = blocks.apply_to(audio).unwrap();
        statuses.into_iter().map(|status| status.state).collect()
    }

    #[test]
    fn blocks_an_app_once_it_uses_audio() {
        let folder = TestFolder::new();
        let mut blocks = folder.open();
        blocks.add_rule(rule(GAME, false)).unwrap();

        let audio = FakeAudio::default();
        assert_eq!(apply(&mut blocks, &audio), [BlockState::WaitingToBlock]);

        audio.running.borrow_mut().push(GAME);
        audio.not_using_audio.set(true);
        assert_eq!(apply(&mut blocks, &audio), [BlockState::WaitingToBlock]);

        audio.not_using_audio.set(false);
        assert_eq!(apply(&mut blocks, &audio), [BlockState::Blocked]);
        assert_eq!(
            audio.route_of(GAME, Flow::Playback).as_deref(),
            Some("silent Playback")
        );
        assert_eq!(audio.route_of(GAME, Flow::Recording), None);
    }

    #[test]
    fn unblocks_an_app_once_it_uses_audio() {
        let folder = TestFolder::new();
        let audio = FakeAudio::running(&[GAME]);
        audio.add_route(GAME, Flow::Playback, "headset");
        let mut blocks = folder.open();
        blocks.add_rule(rule(GAME, true)).unwrap();
        apply(&mut blocks, &audio);
        blocks.remove_rule(Path::new(GAME)).unwrap();
        drop(blocks);

        // It's closed, so it waits, even across a restart.
        audio.running.borrow_mut().clear();
        let mut blocks = folder.open();
        assert_eq!(apply(&mut blocks, &audio), [BlockState::WaitingToUnblock]);

        audio.running.borrow_mut().push(GAME);
        assert_eq!(apply(&mut blocks, &audio), []);
        assert_eq!(
            audio.route_of(GAME, Flow::Playback).as_deref(),
            Some("headset")
        );
        assert_eq!(audio.route_of(GAME, Flow::Recording), None);
    }

    #[test]
    fn unblocks_just_the_mic() {
        let folder = TestFolder::new();
        let audio = FakeAudio::running(&[GAME]);
        let mut blocks = folder.open();
        blocks.add_rule(rule(GAME, true)).unwrap();
        apply(&mut blocks, &audio);
        assert!(audio.route_of(GAME, Flow::Recording).is_some());

        blocks.add_rule(rule(GAME, false)).unwrap();
        assert_eq!(apply(&mut blocks, &audio), [BlockState::Blocked]);
        assert_eq!(blocks.rules(), [rule(GAME, false)]);
        assert!(audio.route_of(GAME, Flow::Playback).is_some());
        assert_eq!(audio.route_of(GAME, Flow::Recording), None);
    }

    #[test]
    fn blocks_an_app_again_after_it_changes() {
        let folder = TestFolder::new();
        let old = r"C:\Discord\app-1.0.1\Discord.exe";
        let new = r"C:\Discord\app-1.0.2\Discord.exe";
        let audio = FakeAudio::running(&[old]);
        let mut blocks = folder.open();
        blocks.add_rule(rule(old, false)).unwrap();
        apply(&mut blocks, &audio);

        // Something else took the block off
        audio.routes.borrow_mut().clear();
        apply(&mut blocks, &audio);
        assert!(audio.route_of(old, Flow::Playback).is_some());

        // An update moved it
        *audio.running.borrow_mut() = vec![new];
        assert_eq!(apply(&mut blocks, &audio), [BlockState::Blocked]);
        assert!(audio.route_of(new, Flow::Playback).is_some());
    }

    #[test]
    fn forgets_a_version_that_was_replaced_before_it_was_unblocked() {
        let folder = TestFolder::new();
        // Neither exists on disk.
        let old = r"C:\Discord\app-1.0.1\Discord.exe";
        let new = r"C:\Discord\app-1.0.2\Discord.exe";
        let audio = FakeAudio::running(&[old]);
        let mut blocks = folder.open();
        blocks.add_rule(rule(old, false)).unwrap();
        apply(&mut blocks, &audio);

        audio.running.borrow_mut().clear();
        blocks.remove_rule(Path::new(old)).unwrap();
        assert_eq!(apply(&mut blocks, &audio), [BlockState::WaitingToUnblock]);

        audio.running.borrow_mut().push(new);
        assert_eq!(apply(&mut blocks, &audio), []);
        assert_eq!(audio.route_of(new, Flow::Playback), None);
    }

    #[test]
    fn retries_after_a_failure_without_losing_the_way_back() {
        let folder = TestFolder::new();
        let audio = FakeAudio::running(&[GAME]);
        audio.add_route(GAME, Flow::Playback, "headset");
        let mut blocks = folder.open();
        blocks.add_rule(rule(GAME, false)).unwrap();

        audio.fails.set(true);
        assert!(matches!(
            apply(&mut blocks, &audio)[..],
            [BlockState::Failed(_)]
        ));
        audio.fails.set(false);
        assert_eq!(apply(&mut blocks, &audio), [BlockState::Blocked]);
        blocks.remove_rule(Path::new(GAME)).unwrap();
        assert_eq!(apply(&mut blocks, &audio), []);
        assert_eq!(
            audio.route_of(GAME, Flow::Playback).as_deref(),
            Some("headset")
        );
    }

    #[test]
    fn never_goes_back_to_the_silent_device() {
        let folder = TestFolder::new();
        let audio = FakeAudio::running(&[GAME]);
        audio.add_route(GAME, Flow::Playback, "SILENT playback");
        let mut blocks = folder.open();
        blocks.add_rule(rule(GAME, false)).unwrap();
        apply(&mut blocks, &audio);
        blocks.remove_rule(Path::new(GAME)).unwrap();
        apply(&mut blocks, &audio);
        assert_eq!(audio.route_of(GAME, Flow::Playback), None);
    }

    #[test]
    fn remembers_the_chosen_device() {
        let folder = TestFolder::new();
        let device = SilentDevice {
            id: "id".into(),
            name: "Virtual cable".into(),
        };
        let mut blocks = folder.open();
        blocks
            .set_silent_device(Flow::Playback, Some(device.clone()))
            .unwrap();
        drop(blocks);

        let mut blocks = folder.open();
        assert_eq!(blocks.silent_device(Flow::Playback), Some(&device));
        assert_eq!(blocks.silent_device(Flow::Recording), None);
        blocks.set_silent_device(Flow::Playback, None).unwrap();
        drop(blocks);
        assert_eq!(folder.open().silent_device(Flow::Playback), None);
    }

    #[test]
    fn unblocks_every_app() {
        let folder = TestFolder::new();
        let other = r"C:\Games\other.exe";
        let audio = FakeAudio::running(&[GAME, other]);
        let mut blocks = folder.open();
        blocks.add_rule(rule(GAME, true)).unwrap();
        blocks.add_rule(rule(other, false)).unwrap();
        apply(&mut blocks, &audio);

        // One's closed, so it has to wait.
        audio.running.borrow_mut().pop();
        blocks.remove_all_rules().unwrap();
        let statuses = blocks.apply_to(&audio).unwrap();
        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].exe, Path::new(other));
        assert_eq!(statuses[0].state, BlockState::WaitingToUnblock);
        assert_eq!(audio.route_of(GAME, Flow::Playback), None);
    }

    #[test]
    fn keeps_blocks_made_before_there_were_rules() {
        let folder = TestFolder::new();
        fs::create_dir_all(&folder.0).unwrap();
        let json = r#"{"C:\\Games\\game.exe": {"playback": null}}"#;
        fs::write(folder.0.join(APPLIED_FILE), json).unwrap();
        assert_eq!(folder.open().rules(), [rule(GAME, false)]);
    }

    #[test]
    fn refuses_files_it_cannot_read() {
        let folder = TestFolder::new();
        fs::create_dir_all(&folder.0).unwrap();
        fs::write(folder.0.join(RULES_FILE), "not json").unwrap();
        assert!(matches!(
            Blocks::open(&folder.0),
            Err(BlockError::Storage(..))
        ));
    }

    #[test]
    fn picks_the_silent_device_for_each_direction() {
        let device = |name: &str, flow| Device {
            id: format!("{{id of {name}}}"),
            name: name.to_owned(),
            flow,
            default_for: Vec::new(),
        };
        // Steam's microphone has a playback side too, which isn't the one to use.
        let devices = [
            device("Speakers (Steam Streaming Microphone)", Flow::Playback),
            device("Speakers (Steam Streaming Speakers)", Flow::Playback),
            device("Microphone (Steam Streaming Microphone)", Flow::Recording),
        ];
        assert_eq!(
            find_silent_device(&devices, Flow::Playback, None).unwrap(),
            &devices[1]
        );
        assert_eq!(
            find_silent_device(&devices, Flow::Recording, None).unwrap(),
            &devices[2]
        );
        assert!(matches!(
            find_silent_device(&devices[..1], Flow::Playback, None),
            Err(BlockError::NoSilentDevice(Flow::Playback))
        ));

        // One the user chose is never swapped for another, since that could be heard.
        let chosen = SilentDevice {
            id: devices[0].id.clone(),
            name: devices[0].name.clone(),
        };
        assert_eq!(
            find_silent_device(&devices, Flow::Playback, Some(&chosen)).unwrap(),
            &devices[0]
        );
        assert!(matches!(
            find_silent_device(&devices[1..], Flow::Playback, Some(&chosen)),
            Err(BlockError::SilentDeviceMissing(_))
        ));
    }
}
