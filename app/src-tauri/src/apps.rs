//! The apps to choose from, and how they look.

use std::collections::HashMap;
use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use mic_router_audio::{
    AppStatus, BlockState, MicApp, MicUse, RunningApp, is_same_app, recent_mic_users, running_apps,
};
use serde::Serialize;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::lock;

/// Sharp at 200% scaling, for an icon shown at 32 pixels.
const ICON_SIZE: i32 = 64;

/// Mirrored by `App` in app/src/commands.ts.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct App {
    exe: PathBuf,
    name: String,
    state: State,
    /// Whether its mic is blocked too.
    mic: bool,
    using_audio: bool,
    /// When it last started using the microphone, in milliseconds since 1970.
    last_used_mic: Option<u64>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum State {
    NotBlocked,
    Blocked,
    WaitingToBlock,
    WaitingToUnblock,
    Failed { error: String },
}

impl From<&BlockState> for State {
    fn from(state: &BlockState) -> Self {
        match state {
            BlockState::Blocked => Self::Blocked,
            BlockState::WaitingToBlock => Self::WaitingToBlock,
            BlockState::WaitingToUnblock => Self::WaitingToUnblock,
            BlockState::Failed(error) => Self::Failed {
                error: error.clone(),
            },
        }
    }
}

/// Apps with rules, then ones using audio, then ones that have used the microphone.
pub fn list(statuses: &[AppStatus]) -> Result<Vec<App>, String> {
    let running = running_apps().map_err(|error| error.to_string())?;
    // Only adds apps that aren't running, so the list is still useful without it.
    let mic_uses = recent_mic_users().unwrap_or_default();
    Ok(combine(statuses, &running, &mic_uses, |exe| exe.is_file())
        .into_iter()
        .map(|app| App {
            name: display_name(&app.exe),
            ..app
        })
        .collect())
}

/// Lists each app once, however many versions of it there are. Names are left empty.
fn combine(
    statuses: &[AppStatus],
    running: &[RunningApp],
    mic_uses: &[MicUse],
    exists: impl Fn(&Path) -> bool,
) -> Vec<App> {
    let running = running.iter().map(|app| &app.exe);
    let mic_uses: Vec<(&PathBuf, &MicUse)> = mic_uses
        .iter()
        .filter_map(|mic_use| match &mic_use.app {
            MicApp::Desktop(exe) => Some((exe, mic_use)),
            // Windows doesn't route Store apps by path.
            MicApp::Packaged(_) => None,
        })
        .collect();

    let mut apps: Vec<App> = Vec::new();
    for status in statuses {
        // Several versions of an app can be waiting to be unblocked.
        if !apps.iter().any(|app| is_same_app(&app.exe, &status.exe)) {
            apps.push(App {
                exe: status.exe.clone(),
                name: String::new(),
                state: (&status.state).into(),
                mic: status.mic,
                using_audio: false,
                last_used_mic: None,
            });
        }
    }
    let others = running
        .clone()
        .chain(mic_uses.iter().map(|(exe, _)| *exe).filter(|e| exists(e)));
    for exe in others.filter(|exe| !is_part_of_windows(exe)) {
        if !apps.iter().any(|app| is_same_app(&app.exe, exe)) {
            apps.push(App {
                exe: exe.clone(),
                name: String::new(),
                state: State::NotBlocked,
                mic: false,
                using_audio: false,
                last_used_mic: None,
            });
        }
    }
    for app in &mut apps {
        app.using_audio = running.clone().any(|exe| is_same_app(exe, &app.exe));
        app.last_used_mic = mic_uses
            .iter()
            .filter(|(exe, _)| is_same_app(exe, &app.exe))
            .filter_map(|(_, mic_use)| mic_use.last_started.duration_since(UNIX_EPOCH).ok())
            .map(|time| time.as_millis() as u64)
            .max();
    }
    apps
}

fn is_part_of_windows(exe: &Path) -> bool {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let windows: Vec<_> = Path::new(&windows).iter().collect();
    let exe: Vec<_> = exe.iter().collect();
    exe.len() > windows.len()
        && exe
            .iter()
            .zip(&windows)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// What to call an app: its Steam folder, since games' exes are rarely named well, or else the
/// description that its maker gave the exe, or else its file name.
pub fn display_name(exe: &Path) -> String {
    steam_folder(exe)
        .or_else(|| file_description(exe))
        .unwrap_or_else(|| {
            exe.file_stem()
                .unwrap_or(exe.as_os_str())
                .to_string_lossy()
                .into_owned()
        })
}

/// The game's folder in `steamapps\common`.
fn steam_folder(exe: &Path) -> Option<String> {
    let mut folders = exe.parent()?.iter();
    while let Some(folder) = folders.next() {
        if folder.eq_ignore_ascii_case("steamapps") {
            return (folders.next()?.eq_ignore_ascii_case("common"))
                .then(|| folders.next())
                .flatten()
                .map(|game| game.to_string_lossy().into_owned());
        }
    }
    None
}

fn file_description(exe: &Path) -> Option<String> {
    let path = HSTRING::from(exe);
    // SAFETY: the buffer is as long as Windows asks for. The pointers from VerQueryValueW are into
    // it, with the lengths it gives, and are only read while it's alive.
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut info = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, info.as_mut_ptr().cast()).ok()?;
        let query = |name: PCWSTR| {
            let mut value: *mut c_void = std::ptr::null_mut();
            let mut length = 0;
            VerQueryValueW(info.as_ptr().cast(), name, &mut value, &mut length)
                .as_bool()
                .then_some((value, length as usize))
                .filter(|(value, length)| !value.is_null() && *length > 0)
        };

        let (language, length) = query(w!(r"\VarFileInfo\Translation"))?;
        if length < 4 {
            return None;
        }
        let [language, code_page] = language.cast::<[u16; 2]>().read_unaligned();
        let name = format!(r"\StringFileInfo\{language:04x}{code_page:04x}\FileDescription");
        let (text, length) = query(PCWSTR(HSTRING::from(name).as_ptr()))?;
        let text = std::slice::from_raw_parts(text.cast::<u16>(), length);
        let text = String::from_utf16_lossy(text);
        let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
        (!text.is_empty()).then(|| text.to_owned())
    }
}

/// An exe's icon, as a PNG in a data URL.
pub fn icon(exe: &Path) -> Option<String> {
    let mut path = [0u16; 260];
    let exe: Vec<u16> = OsStr::encode_wide(exe.as_os_str()).collect();
    // The last one has to stay null.
    path[..259].get_mut(..exe.len())?.copy_from_slice(&exe);

    let mut icons = [HICON::default()];
    // SAFETY: the path is null-terminated. The icon is destroyed once, after its last use.
    let image = unsafe {
        PrivateExtractIconsW(&path, 0, ICON_SIZE, ICON_SIZE, Some(&mut icons), None, 0);
        if icons[0].is_invalid() {
            return None;
        }
        let image = read_icon(icons[0]);
        let _ = DestroyIcon(icons[0]);
        image?
    };
    let png = encode_png(&image)?;
    Some(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(png)
    ))
}

struct Image {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// # Safety
/// `icon` must be a live icon.
unsafe fn read_icon(icon: HICON) -> Option<Image> {
    let mut info = ICONINFO::default();
    // SAFETY: the icon is live, and the bitmaps made for `info` are deleted once.
    unsafe {
        GetIconInfo(icon, &mut info).ok()?;
        let image = read_bitmap(info.hbmColor);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        image
    }
}

/// # Safety
/// `bitmap` must be a live bitmap, or null.
unsafe fn read_bitmap(bitmap: HBITMAP) -> Option<Image> {
    let mut size = BITMAP::default();
    // SAFETY: the bitmap is live, `size` is as long as it says, and the buffer fits the 32-bit
    // rows that `info` asks for.
    let mut pixels = unsafe {
        let written = GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut size).cast()),
        );
        if written == 0 || size.bmWidth <= 0 || size.bmHeight <= 0 {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.bmWidth,
                // Negative for rows from the top down.
                biHeight: -size.bmHeight,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; size.bmWidth as usize * size.bmHeight as usize * 4];
        let screen = GetDC(None);
        let rows = GetDIBits(
            screen,
            bitmap,
            0,
            size.bmHeight as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        if rows != size.bmHeight {
            return None;
        }
        pixels
    };

    // Windows gives BGRA. Old icons have no alpha at all, which would make them invisible.
    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        if !has_alpha {
            pixel[3] = 255;
        }
    }
    Some(Image {
        width: size.bmWidth as u32,
        height: size.bmHeight as u32,
        rgba: pixels,
    })
}

fn encode_png(image: &Image) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&image.rgba).ok()?;
    writer.finish().ok()?;
    Some(bytes)
}

/// Icons that have been read, since reading one takes a while.
#[derive(Default)]
pub struct Icons(Mutex<HashMap<PathBuf, Option<String>>>);

impl Icons {
    pub fn get(&self, exe: PathBuf) -> Option<String> {
        let mut icons = lock(&self.0);
        icons.entry(exe).or_insert_with_key(|exe| icon(exe)).clone()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn mic_use(exe: &str, seconds: u64) -> MicUse {
        MicUse {
            app: MicApp::Desktop(exe.into()),
            last_started: UNIX_EPOCH + Duration::from_secs(seconds),
            in_use: false,
        }
    }

    #[test]
    fn lists_each_app_once() {
        let status = |exe: &str| AppStatus {
            exe: exe.into(),
            mic: false,
            state: BlockState::WaitingToUnblock,
        };
        let statuses = [
            status(r"C:\Discord\app-1.0.1\Discord.exe"),
            status(r"C:\Discord\app-1.0.2\Discord.exe"),
        ];
        let running = [RunningApp {
            exe: r"C:\Discord\app-1.0.2\Discord.exe".into(),
            process_ids: vec![1],
        }];
        let mic_uses = [
            mic_use(r"C:\Discord\app-1.0.2\Discord.exe", 20),
            mic_use(r"C:\Discord\app-1.0.1\Discord.exe", 10),
            mic_use(r"C:\Games\game.exe", 5),
            mic_use(r"C:\Games\deleted.exe", 4),
            mic_use(r"C:\Windows\System32\rundll32.exe", 3),
        ];
        let apps = combine(&statuses, &running, &mic_uses, |exe| {
            !exe.ends_with("deleted.exe")
        });

        let exes: Vec<_> = apps.iter().map(|app| app.exe.to_str().unwrap()).collect();
        assert_eq!(
            exes,
            [r"C:\Discord\app-1.0.1\Discord.exe", r"C:\Games\game.exe"]
        );
        assert_eq!(apps[0].state, State::WaitingToUnblock);
        assert!(apps[0].using_audio);
        assert_eq!(apps[0].last_used_mic, Some(20_000));
        assert_eq!(apps[1].state, State::NotBlocked);
        assert!(!apps[1].using_audio);
    }

    #[test]
    fn names_steam_games_by_folder() {
        let name = |exe: &str| steam_folder(Path::new(exe));
        assert_eq!(
            name(r"D:\SteamLibrary\steamapps\common\Grounded\Maine\Binaries\Win64\Maine.exe"),
            Some("Grounded".into())
        );
        assert_eq!(name(r"C:\Steam\steamapps\common\stray.exe"), None);
        assert_eq!(name(r"C:\Steam\steam.exe"), None);
    }

    #[test]
    fn reads_names_and_icons_of_exes() {
        // Every Windows has it, with both.
        let explorer = Path::new(r"C:\Windows\explorer.exe");
        assert!(file_description(explorer).is_some());
        assert!(
            icon(explorer)
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert_eq!(file_description(Path::new(r"C:\missing.exe")), None);
        assert_eq!(icon(Path::new(r"C:\missing.exe")), None);
    }
}
