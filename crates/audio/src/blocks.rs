//! Blocks apps' voice chat by routing it to silent devices, and remembers how to undo that.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::devices::{Device, Flow, Role, devices};
use crate::process::process_path;
use crate::routes;
use crate::sessions::sessions;

/// Virtual devices that Steam installs. Nothing is heard from them unless Steam is streaming.
const SILENT_PLAYBACK: &str = "Steam Streaming Speakers";
const SILENT_RECORDING: &str = "Steam Streaming Microphone";

/// The routes an app had before it was blocked, for each flow that's blocked.
type PreviousRoutes = BTreeMap<Flow, Option<String>>;

/// The blocked apps, saved to a file so they can be put back after a restart.
#[derive(Debug)]
pub struct Blocks {
    file: PathBuf,
    apps: BTreeMap<PathBuf, PreviousRoutes>,
}

#[derive(Debug)]
pub struct BlockedApp {
    pub exe: PathBuf,
    pub flows: Vec<Flow>,
    /// Whether Windows still has every route in place, or `None` if the app isn't using audio, so
    /// Windows can't say.
    pub in_place: Option<bool>,
}

#[derive(Debug)]
pub enum BlockError {
    /// Windows only changes routes for a process that has used audio.
    NotUsingAudio(String),
    NotBlocked(PathBuf),
    NoSilentDevice(Flow),
    Storage(PathBuf, io::Error),
    Windows(windows::core::Error),
}

impl fmt::Display for BlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotUsingAudio(app) => {
                write!(f, "{app} isn't using audio: start it, then try again")
            }
            Self::NotBlocked(exe) => write!(f, "{} isn't blocked", exe.display()),
            Self::NoSilentDevice(flow) => {
                let name = match flow {
                    Flow::Playback => SILENT_PLAYBACK,
                    Flow::Recording => SILENT_RECORDING,
                };
                write!(
                    f,
                    "no \"{name}\" device, which Steam installs, to send audio to"
                )
            }
            Self::Storage(file, error) => write!(f, "{}: {error}", file.display()),
            Self::Windows(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BlockError {}

impl From<windows::core::Error> for BlockError {
    fn from(error: windows::core::Error) -> Self {
        Self::Windows(error)
    }
}

impl Blocks {
    /// Reads the blocks saved in `file`, which doesn't have to exist yet.
    pub fn load(file: PathBuf) -> Result<Self, BlockError> {
        let apps = match fs::read(&file) {
            Ok(json) => serde_json::from_slice(&json)
                .map_err(|error| BlockError::Storage(file.clone(), error.into()))?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(BlockError::Storage(file, error)),
        };
        Ok(Self { file, apps })
    }

    /// Blocks exactly `flows` of an app's voice chat, putting back any others blocked before.
    /// Returns the app's exe.
    pub fn block(&mut self, app: &str, flows: &[Flow]) -> Result<PathBuf, BlockError> {
        let target = RunningApp::find(app)?;
        let devices = devices()?;
        let mut silent = BTreeMap::new();
        for &flow in flows {
            silent.insert(flow, silent_route(&devices, flow)?);
        }

        let mut previous = self.apps.get(&target.exe).cloned().unwrap_or_default();
        let already_blocked: Vec<Flow> = previous.keys().copied().collect();
        for (&flow, silent) in &silent {
            if let Entry::Vacant(entry) = previous.entry(flow) {
                entry.insert(route_to_restore(target.route(flow)?, silent));
            }
        }
        // Saved before anything changes, so there's always a way back.
        self.apps.insert(target.exe.clone(), previous.clone());
        self.save()?;

        let applied = silent
            .iter()
            .try_for_each(|(&flow, silent)| target.set_route(flow, Some(silent)));
        if let Err(error) = applied {
            // Some may have been applied. Any that can't be undone either stay saved.
            let _ = self.restore(&target, |flow| !already_blocked.contains(&flow));
            return Err(error);
        }
        self.restore(&target, |flow| !flows.contains(&flow))?;
        Ok(target.exe)
    }

    /// Puts an app's routes back as they were before it was blocked. Returns the app's exe.
    pub fn unblock(&mut self, app: &str) -> Result<PathBuf, BlockError> {
        let target = RunningApp::find(app)?;
        if !self.apps.contains_key(&target.exe) {
            return Err(BlockError::NotBlocked(target.exe));
        }
        self.restore(&target, |_| true)?;
        Ok(target.exe)
    }

    pub fn blocked(&self) -> Result<Vec<BlockedApp>, BlockError> {
        let devices = devices()?;
        self.apps
            .iter()
            .map(|(exe, previous)| {
                let flows: Vec<Flow> = previous.keys().copied().collect();
                let in_place = match RunningApp::find(&exe.to_string_lossy()) {
                    Ok(target) => Some(target.is_silenced(&devices, &flows)?),
                    Err(BlockError::NotUsingAudio(_)) => None,
                    Err(error) => return Err(error),
                };
                Ok(BlockedApp {
                    exe: exe.clone(),
                    flows,
                    in_place,
                })
            })
            .collect()
    }

    fn restore(
        &mut self,
        target: &RunningApp,
        should_restore: impl Fn(Flow) -> bool,
    ) -> Result<(), BlockError> {
        let mut previous = self.apps.remove(&target.exe).unwrap_or_default();
        let mut result = Ok(());
        for flow in Flow::ALL.into_iter().filter(|&flow| should_restore(flow)) {
            if let Some(route) = previous.get(&flow) {
                result = target.set_route(flow, route.as_deref());
                if result.is_err() {
                    break;
                }
                previous.remove(&flow);
            }
        }
        // Whatever couldn't be put back stays saved, to try again.
        if !previous.is_empty() {
            self.apps.insert(target.exe.clone(), previous);
        }
        let saved = self.save();
        result.and(saved)
    }

    fn save(&self) -> Result<(), BlockError> {
        let write = || {
            if let Some(directory) = self.file.parent() {
                fs::create_dir_all(directory)?;
            }
            // Replaced in one step, so a crash can't leave half a file.
            let partial = self.file.with_extension("json.tmp");
            fs::write(&partial, serde_json::to_vec_pretty(&self.apps)?)?;
            fs::rename(&partial, &self.file)
        };
        write().map_err(|error| BlockError::Storage(self.file.clone(), error))
    }
}

/// The processes of one exe that have used audio. Never empty.
struct RunningApp {
    exe: PathBuf,
    process_ids: Vec<u32>,
}

impl RunningApp {
    fn find(app: &str) -> Result<Self, BlockError> {
        let mut found: Option<Self> = None;
        for session in sessions()? {
            // Processes can exit partway through, or belong to another user.
            let Ok(exe) = process_path(session.process_id) else {
                continue;
            };
            if !matches_app(&exe, app) {
                continue;
            }
            let target = found.get_or_insert_with(|| Self {
                exe: exe.clone(),
                process_ids: Vec::new(),
            });
            if target.exe == exe && !target.process_ids.contains(&session.process_id) {
                target.process_ids.push(session.process_id);
            }
        }
        found.ok_or_else(|| BlockError::NotUsingAudio(app.to_owned()))
    }

    fn route(&self, flow: Flow) -> Result<Option<String>, BlockError> {
        routes::route(self.process_ids[0], flow, Role::Communications)
            .map_err(|error| self.explain(error))
    }

    fn set_route(&self, flow: Flow, route: Option<&str>) -> Result<(), BlockError> {
        for &process_id in &self.process_ids {
            routes::set_route(process_id, flow, Role::Communications, route)
                .map_err(|error| self.explain(error))?;
        }
        Ok(())
    }

    fn is_silenced(&self, devices: &[Device], flows: &[Flow]) -> Result<bool, BlockError> {
        for &flow in flows {
            let Ok(silent) = silent_route(devices, flow) else {
                return Ok(false);
            };
            if !same_route(self.route(flow)?.as_deref(), &silent) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn explain(&self, error: windows::core::Error) -> BlockError {
        if routes::is_not_using_audio(&error) {
            BlockError::NotUsingAudio(self.exe.display().to_string())
        } else {
            error.into()
        }
    }
}

/// Matches a full path, or a file name with or without `.exe`.
fn matches_app(exe: &Path, app: &str) -> bool {
    let matches = |part: Option<&std::ffi::OsStr>| {
        part.is_some_and(|part| part.to_string_lossy().eq_ignore_ascii_case(app))
    };
    matches(Some(exe.as_os_str())) || matches(exe.file_name()) || matches(exe.file_stem())
}

fn silent_route(devices: &[Device], flow: Flow) -> Result<String, BlockError> {
    let name = match flow {
        Flow::Playback => SILENT_PLAYBACK,
        Flow::Recording => SILENT_RECORDING,
    };
    devices
        .iter()
        .find(|device| device.flow == flow && device.name.contains(name))
        .map(|device| routes::interface_path(flow, &device.id))
        .ok_or(BlockError::NoSilentDevice(flow))
}

/// An app already on the silent device with nothing saved was blocked some other way, or the saved
/// file was lost. Restoring that route would leave it blocked, so it goes back to the default.
fn route_to_restore(current: Option<String>, silent: &str) -> Option<String> {
    current.filter(|current| !same_route(Some(current), silent))
}

fn same_route(current: Option<&str>, route: &str) -> bool {
    current.is_some_and(|current| current.eq_ignore_ascii_case(route))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, flow: Flow) -> Device {
        Device {
            id: format!("{{id of {name}}}"),
            name: name.to_owned(),
            flow,
            default_for: Vec::new(),
        }
    }

    #[test]
    fn matches_apps_by_name_or_path() {
        let exe = Path::new(r"C:\Games\Maine-Win64-Shipping.exe");
        for app in [
            "maine-win64-shipping",
            "Maine-Win64-Shipping.EXE",
            r"c:\games\maine-win64-shipping.exe",
        ] {
            assert!(matches_app(exe, app), "{app}");
        }
        for app in ["Maine", "", r"D:\Games\Maine-Win64-Shipping.exe"] {
            assert!(!matches_app(exe, app), "{app}");
        }
    }

    #[test]
    fn picks_the_silent_device_for_each_direction() {
        // Steam's microphone has a playback side too, which isn't the one to use.
        let devices = [
            device("Speakers (Steam Streaming Microphone)", Flow::Playback),
            device("Speakers (Steam Streaming Speakers)", Flow::Playback),
            device("Microphone (Steam Streaming Microphone)", Flow::Recording),
        ];
        assert_eq!(
            silent_route(&devices, Flow::Playback).unwrap(),
            routes::interface_path(Flow::Playback, &devices[1].id)
        );
        assert_eq!(
            silent_route(&devices, Flow::Recording).unwrap(),
            routes::interface_path(Flow::Recording, &devices[2].id)
        );
        assert!(matches!(
            silent_route(&devices[..1], Flow::Playback),
            Err(BlockError::NoSilentDevice(Flow::Playback))
        ));
    }

    #[test]
    fn never_restores_an_app_to_the_silent_device() {
        assert_eq!(route_to_restore(None, "silent"), None);
        assert_eq!(route_to_restore(Some("SILENT".into()), "silent"), None);
        assert_eq!(
            route_to_restore(Some("headset".into()), "silent"),
            Some("headset".into())
        );
    }

    #[test]
    fn saves_and_loads_blocks() {
        let directory =
            std::env::temp_dir().join(format!("mic-router-test-{}", std::process::id()));
        let file = directory.join("blocks.json");
        let mut blocks = Blocks::load(file.clone()).unwrap();
        assert!(blocks.apps.is_empty());

        blocks.apps.insert(
            r"C:\Games\game.exe".into(),
            BTreeMap::from([
                (Flow::Playback, None),
                (Flow::Recording, Some("headset".into())),
            ]),
        );
        blocks.save().unwrap();
        assert_eq!(Blocks::load(file.clone()).unwrap().apps, blocks.apps);

        fs::write(&file, "not json").unwrap();
        assert!(matches!(Blocks::load(file), Err(BlockError::Storage(..))));
        fs::remove_dir_all(directory).unwrap();
    }
}
