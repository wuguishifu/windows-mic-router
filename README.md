# Windows Mic Router

Stops individual Windows apps from using voice chat audio, so they can't force Bluetooth headphones into hands-free mode.

Some games open a voice chat stream whether or not anyone is talking. Windows then switches Bluetooth headphones from stereo to the low-quality hands-free profile. This tool sends an app's voice chat playback, and optionally its microphone, to silent virtual devices instead, and leaves the rest of its sound alone.

## Usage

There's only a command line so far. Windows can only change an app that's running and has used audio, so anything else waits until then, as long as `mic-router watch` is running. Once a block is in place, Windows remembers it when the app restarts.

```powershell
mic-router list                       # devices, apps using them, recent mic users
mic-router block Discord.exe          # block the voice chat it plays, which is usually enough
mic-router block Discord.exe --mic    # block its mic too, so nobody hears you
mic-router unblock Discord.exe        # put everything back
mic-router status                     # blocked apps
mic-router watch                      # keep blocks in place until stopped
```

It needs the virtual audio devices that Steam installs, and Windows 11.

## Development

Needs Rust, the Visual Studio C++ build tools, Node and pnpm. The app's UI has to be built once before Rust can compile the workspace.

```powershell
cd app
pnpm install
pnpm build
pnpm tauri dev                          # run the app
cargo run -p mic-router-cli -- --help   # run the command line
cargo test --workspace
```

## Releases

Every merge to `main` publishes a prerelease with the patch version bumped. For a stable release, run the **Release** workflow by hand and choose a major, minor or patch bump. To skip a prerelease, put `no-deploy` in the PR title and squash merge it.
