# Windows Mic Router

Stops individual Windows apps from using voice chat audio, so they can't force Bluetooth headphones into hands-free mode.

Some games open a voice chat stream whether or not anyone is talking. Windows then switches Bluetooth headphones from stereo to the low-quality hands-free profile. This tool sends an app's voice chat playback and microphone to silent virtual devices instead, and leaves the rest of its sound alone.

## Development

Needs Rust and the Visual Studio C++ build tools.

```powershell
cargo run -p mic-router-cli -- --help
cargo test --workspace
```

## Releases

Every merge to `main` publishes a prerelease with the patch version bumped. For a stable release, run the **Release** workflow by hand and choose a major, minor or patch bump. To skip a prerelease, put `no-deploy` in the PR title and squash merge it.
