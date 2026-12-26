<p align="center"><img src="docs/logo.svg" width="112" alt="BakuEdit logo"></p>
<h1 align="center">BakuEdit</h1>
<p align="center"><b>Your vision. Your timeline. No limits.</b><br>An open-source video editor for macOS, Windows and Linux that works on your computer and nowhere else.</p>

![The editor with four clips, a title and music](docs/screenshots/editor.png)

BakuEdit cuts, animates, colors and mixes video. It has no account, no watermark and no telemetry, and it never uploads your media. Projects are plain JSON files.

**State: 0.1.0, a first version.** It was built and tested on one Mac with Apple Silicon. Windows and Linux builds are set up but were never run on real computers. [docs/STATUS.md](docs/STATUS.md) lists what was checked and what was not.

## Features

- **Timeline** with any number of tracks for video, sound, text, captions, overlays and adjustment layers. Split, trim, ripple, slip, slide, snapping, markers, groups, compound clips, and 200 steps of undo
- **Motion**: keyframes with a curve editor for position, scale, rotation, crop, color, effects, volume and more. 41 animations, 25 transitions, speed ramps, reverse, freeze frames
- **Picture**: 27 effects, 22 filters, 18 color controls, curves, `.cube` color tables, 14 blend modes, masks, green screen, stabilizing. HDR recordings are converted to a standard picture
- **Text**: 25 styles, animated by letter, word or line, with outline, shadow, gradient and background. 36 stickers and 10 shapes
- **Sound**: mixer, equalizer, noise reduction, compressor, limiter, pitch, ducking under speech, beat detection, loudness. Voice-over recording
- **Local assistance**: captions with word highlighting, background removal, tracking, removing silence, finding scenes, reframing for other formats. Everything runs on your computer, and models are downloaded only when you ask for them
- **Export** to H.264, H.265, VP9, AV1, ProRes, GIF, picture sequences and sound files, with hardware encoding where it works, a queue, and a check of the finished file
- **30 templates**, and a way to make and share your own
- **Safe work**: autosave, backups, recovery after a crash, finding moved files, and archives with all media

| | |
| --- | --- |
| ![Keyframe curves](docs/screenshots/keyframes.png) | ![Export](docs/screenshots/export.png) |
| ![Using a template](docs/screenshots/template.png) | ![Light theme](docs/screenshots/light.png) |

## Install

There are no published downloads yet. [Build it yourself](docs/BUILDING.md) for now: it is one command after the setup.

**FFmpeg is needed** and is not included, because its license and the patents on some formats depend on how it was built and where you live.

| System | Command |
| --- | --- |
| macOS | `brew install ffmpeg` |
| Windows | `winget install Gyan.FFmpeg` |
| Ubuntu, Debian | `sudo apt install ffmpeg` |
| Fedora | `sudo dnf install ffmpeg` with RPM Fusion |

BakuEdit finds it on the search path and in the usual folders. Another folder can be set in **Settings → General**.

The installers are **not signed**. macOS refuses the app at first: open **System Settings → Privacy & Security** and choose **Open Anyway**. Windows shows a SmartScreen warning.

### Systems

| | Minimum | Tested |
| --- | --- | --- |
| macOS | 12, Apple Silicon or Intel | 27.3 on an Apple M2 |
| Windows | 10 (64-bit) with WebView2 | not yet |
| Linux | glibc 2.35, WebKitGTK 4.1, X11 or Wayland | not yet |

8 GB of memory are enough for 1080p. 16 GB and a graphics card with Metal, Vulkan or DirectX 12 are better for 4K. Without one, BakuEdit draws with the processor, which is much slower.

## Sounds

366 original sounds in 10 packs: 108 pieces of music, 202 effects, 30 ambiences and 26 transitions. BakuEdit Essentials with 57 sounds comes with the app. The other nine are built from this repository with `yarn audio` and installed as files under **Library → Packs**. There is no online library yet.

| Pack | Sounds | Size |
| --- | --- | --- |
| BakuEdit Essentials | 57 | 9.1 MB |
| Cinematic Music Pack | 29 | 56.9 MB |
| Creator Music Pack | 33 | 51.1 MB |
| Fitness Music Pack | 37 | 17.6 MB |
| Business Music Pack | 17 | 22.7 MB |
| Podcast Sound Effects Pack | 60 | 2.1 MB |
| Nature Ambience Pack | 54 | 18.1 MB |
| Technology Sound Effects Pack | 19 | 0.5 MB |
| Cinematic Transitions Pack | 41 | 1.8 MB |
| Retro Audio Pack | 19 | 5.7 MB |

All of them were synthesized by a program in this repository and are under [CC0 1.0](docs/AUDIO_LICENSES.md), so they may be used in commercial videos. Nobody can promise that an automatic copyright system will never raise a claim. The license records can help to answer one.

## Captions and background removal

Both are optional and work offline after the setup.

- **Captions**: install [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (`brew install whisper-cpp`), then choose a model in **Settings → Local AI**, from 78 MB to 1.5 GB.
- **Background removal**: choose U²-Net in the same place (5 MB). It finds the main subject. Fine hair is approximate.

## Development

```sh
yarn install
yarn tauri dev      # run
yarn tauri build    # app and installers
yarn test           # interface
cargo test --workspace
yarn e2e            # the whole path, from import to a checked export
```

[BUILDING.md](docs/BUILDING.md) has the requirements for each system and all commands. The engine is written in Rust and draws preview and export with the same code. The interface is React in a Tauri window. [ARCHITECTURE.md](docs/ARCHITECTURE.md) explains it.

## Contribute

Templates, looks, animations, color tables and sounds can be made in the app and shared as files, without touching the code. [CONTRIBUTING.md](CONTRIBUTING.md) explains how, also for sounds and their licenses.

| Format | |
| --- | --- |
| [Project](docs/PROJECT_FORMAT.md) | `.bakuedit` |
| [Template](docs/TEMPLATE_FORMAT.md) | `.bakutemplate` |
| [Asset pack](docs/ASSET_PACK_FORMAT.md) | `.bakupack` |
| [Catalog](docs/AUDIO_CATALOG_FORMAT.md) | for a library on a web server |

## Known limits

- Colors are 8-bit Rec. 709. HDR recordings can be used, but not exported as HDR.
- Screen recording on Linux needs X11. Recordings contain the microphone, but not the sound of the system.
- Some complex timelines cannot play in real time. BakuEdit then shows how many frames it left out. A lower preview resolution or proxies help, and the export is not affected.
- The interface is in English only.

More in [STATUS.md](docs/STATUS.md) and the [roadmap](docs/ROADMAP.md).

## License

[MIT](LICENSE) for the program, templates and stickers, CC0 1.0 for the sounds. Fonts and libraries keep their own licenses, listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). To report a weakness, see [SECURITY.md](SECURITY.md).
