# Windows Mic Router

Stops individual Windows apps from using voice chat audio, so they can't force Bluetooth headphones into hands-free mode.

Some games open a voice chat stream whether or not anyone is talking. Windows then switches Bluetooth headphones from stereo to the low-quality hands-free profile. This tool sends an app's voice chat playback, and optionally its microphone, to silent virtual devices instead, and leaves the rest of its sound alone.

## Usage

Download `mic-router_<version>_x64-setup.exe` from the [releases](https://github.com/wuguishifu/windows-mic-router/releases) and run it. It isn't signed, so Windows may warn about it first. It needs Windows 11, and a silent device to send voice chat to. By default that's one of the virtual devices that Steam installs, and Settings in the app can pick another.

Turn on an app in the list to block its voice chat. Closing the window leaves Mic Router running in the tray.

Windows can only change an app while it's open and has used audio. Anything else waits until then, as long as Mic Router is running. Windows then remembers the block when the app restarts, even if Mic Router isn't running. Uninstalling Mic Router unblocks apps too, and tells you if some need to be opened first.

### Updates

Mic Router checks for a new version when it starts and every 6 hours, from `https://apps.wuguishifu.dev`, and downloads it. It's installed when you choose **Install**, or else the next time Mic Router starts. Apps stay blocked throughout. It only updates to stable releases unless **Get prereleases** is on in Settings.

### Command line

`mic-router-cli_<version>_x64.exe` in the releases does the same from a terminal, and shares its blocked apps with the app.

```powershell
mic-router list                       # devices, apps using them, recent mic users
mic-router block Discord.exe          # block the voice chat it plays, which is usually enough
mic-router block Discord.exe --mic    # block its mic too, so nobody hears you
mic-router unblock Discord.exe        # put everything back
mic-router status                     # blocked apps
mic-router watch                      # keep blocks in place until stopped
```

## Development

Needs Rust, the Visual Studio C++ build tools, Node and pnpm. The app's UI has to be built once before Rust can compile the workspace.

```powershell
cd app
pnpm install
pnpm build
pnpm tauri dev                          # run the app
pnpm tauri build                        # build the installer
cargo run -p mic-router-cli -- --help   # run the command line
cargo test --workspace
```

## Releases

Every merge to `main` publishes a prerelease with the patch version bumped. For a stable release, run the **Release** workflow by hand and choose a major, minor or patch bump. To skip a prerelease, put `no-deploy` in the PR title and squash merge it.

Releases are signed so that installed copies can trust them as updates, which needs these secrets:

| Secret | Where | What |
| --- | --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | `release` environment | A key made with `pnpm tauri signer generate` in `app`. Keep a copy: without it, installed copies can't be updated. |
| `TAURI_SIGNING_PUBLIC_KEY` | `release` environment | Its public key, which is built into the app. |
| `APPS_DIRECTORY_WEB_API_TOKEN` | Repository | Lets the workflow tell the update endpoint about a release. Without it, apps see the release up to 10 minutes later. |

Builds made anywhere else don't update themselves.
