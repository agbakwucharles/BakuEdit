# Building

## What you need

- [Node.js](https://nodejs.org) 22 or newer and Yarn 1.22 (`corepack enable` or `npm install -g yarn`)
- [Rust](https://rustup.rs) stable. The oldest version is in `Cargo.toml` under `rust-version`.
- `ffmpeg` and `ffprobe` on the search path, version 5 or newer. BakuEdit is tested with 9.0.

| System | Also needed |
| --- | --- |
| macOS 12 or newer | `xcode-select --install`, `brew install ffmpeg` |
| Windows 10 or 11 | Visual Studio Build Tools with C++, WebView2 (part of Windows 11), `winget install Gyan.FFmpeg` |
| Ubuntu, Debian | `sudo apt install build-essential ffmpeg libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev libasound2-dev mesa-vulkan-drivers patchelf` |
| Fedora | `sudo dnf install gcc-c++ webkit2gtk4.1-devel librsvg2-devel libappindicator-gtk3-devel alsa-lib-devel mesa-vulkan-drivers patchelf`, and FFmpeg from RPM Fusion for H.264 |

## Run

```sh
yarn install
yarn tauri dev
```

## Commands

| Command | Purpose |
| --- | --- |
| `yarn tauri build` | App and installers in `target/release/bundle/` |
| `yarn test` | Tests of the interface |
| `yarn typecheck`, `yarn lint` | Types and rules |
| `cargo test --workspace` | Tests of the engine. They draw frames and export files |
| `yarn e2e` | The interface with the engine in a browser |
| `node scripts/start-check.mjs` | Starts the built app and waits until its window works |
| `yarn bridge <folder>` with `yarn dev` | Work on the interface in a normal browser |
| `yarn bench` | Speed of edits in a project with 2000 clips |
| `yarn audio`, `yarn templates` | Make the sound library and the templates again |

`yarn e2e` needs the bridge (`cargo build --example bridge -p bakuedit-engine`) and a browser (`yarn playwright-core install chromium-headless-shell`).

## Command line tool

```sh
cargo run --release -p bakuedit-engine --bin bakuedit-cli -- info
```

It shows the tools and graphics of the computer, exports projects without a window, draws frames, checks packs and templates, and measures speed. `help` lists everything.

## Tests that need more

Four tests need models that are not in the repository and report “skipped” without them:

```sh
BAKUEDIT_TEST_MODELS=<folder with u2netp.onnx and ggml-tiny.bin> \
BAKUEDIT_TEST_PHOTO=<photo> BAKUEDIT_TEST_SPEECH=<recording> BAKUEDIT_TEST_WHISPER=<whisper-cli> \
cargo test -p bakuedit-engine --test analysis -- --nocapture
```

The photo should have a white background.

`BAKUEDIT_SOFTWARE_GPU=1` draws without a graphics card. `BAKUEDIT_FFMPEG_DIR` names a folder with other FFmpeg programs.

## Installers

Each system builds only its own: `dmg` on macOS, `nsis` and `msi` on Windows, `deb`, `rpm` and `appimage` on Linux. For example `yarn tauri build --bundles deb`. The release workflow builds all of them for a version tag and creates a draft.

### Signing

The installers are not signed. On macOS the app has only an ad-hoc signature, so Gatekeeper refuses it at first. To sign and notarize, set the [variables of Tauri](https://tauri.app/distribute/sign/macos/) for the release workflow, build, and check the result before you say so anywhere:

```sh
codesign --verify --deep --strict BakuEdit.app
spctl --assess --type execute --verbose BakuEdit.app
xcrun stapler validate BakuEdit.app
```
