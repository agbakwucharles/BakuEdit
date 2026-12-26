# Architecture

BakuEdit is one Rust engine with a React interface in a Tauri 2 window. The engine knows nothing about windows. The desktop app, the command line tool, the development server and the tests all call the same code, so an export contains what the preview showed.

```
src/                 interface (React, TypeScript, Zustand)
  timeline/ops.ts      every edit: a pure function from project to project
  animations/          easing and keyframes, for handles and curves on screen
  stores/              project with undo, library, jobs, settings
  features/            home, editor, browser, preview, timeline, inspector, mixer, export, …
  lib/engine.ts        the only connection to the engine
src-tauri/           window, menu, files opened from outside, permissions
crates/engine/       everything that touches media
  model.rs             the project document
  scene/, gpu/         compositor and its shaders (wgpu)
  text.rs, shape.rs    text layout and vector shapes
  media/               probing, decoding, thumbnails, waveforms, proxies
  audio/               mixer, analysis, sound card
  player.rs            playback clock and frame queue
  export.rs            encoding and checking of the result
  project/, db.rs      saving, recovery, archives, SQLite
  library/, template.rs, zipsafe.rs   packs, catalog, templates, safe archives
  ai/                  captions, cutout, tracking, stabilizing
  api.rs               the list of requests
crates/synth/        makes the sound library
presets/, templates/ data that interface and engine share
```

## Requests

The interface sends one kind of message: a `Request` from [`api.rs`](../crates/engine/src/api.rs) with a `cmd` and typed fields. Unknown commands and unknown fields are refused. An answer is JSON or raw bytes, for frames, thumbnails and waveforms. Failures are `{ kind, message }`, and the interface shows them.

Work that takes longer runs as a job in a background thread. A job reports real progress, can be cancelled, and leaves no half-written file behind: results are written under a temporary name and renamed at the end.

## Time

All positions are whole ticks. One second has 705,600,000 of them, which all usual frame rates and sample rates divide evenly. Nothing accumulates rounding errors, also not at 23.976 or 59.94 frames per second.

## One picture for preview and export

`scene` turns a project and a moment into a list of layers. `gpu` draws them: transform, crop, color, effects, masks, blend mode, transition. Preview and export differ only in size and in the quality of the decoded source, which may be a proxy in the preview. Tests compare drawn frames with expected colors and geometry.

If there is no usable graphics card, wgpu falls back to the software renderer of the system (WARP on Windows, llvmpipe on Linux).

## Playback

The sound card is the clock. The engine mixes sound ahead in a thread, and the picture follows the number of samples that were really played. A second thread decodes and draws frames ahead. When it is late, frames are left out and counted, and the preview shows that number. Sound never waits for pictures.

This is why the preview does not use Web Audio or a `<video>` element: they cannot follow keyframes, ducking or speed ramps exactly, and WebViews differ between systems.

## FFmpeg

Decoding and encoding happen in separate `ffmpeg` processes that are started with a list of arguments and never through a shell. Only local files are allowed as input. A crash of a decoder cannot take the app with it. The settings show which FFmpeg is used and let you choose another one.

Hardware encoders are tested with a short encoding before they are offered. If one fails during an export, the export starts again in software and says so.

## Memory

Decoded frames, textures and sounds live in caches with a limit from the settings. Media is never sent to the interface as a whole. The timeline draws only the clips that are visible.

## Data on disk

A project is one JSON file ([PROJECT_FORMAT.md](PROJECT_FORMAT.md)). SQLite holds what belongs to the computer: settings, recent projects, installed packs, favorites, own presets and export history. Autosaves and backups lie next to the database. The cache folder can be deleted at any time.

## Choices worth knowing

- Edits live in TypeScript and checks in Rust. An edit is instant, and `Project::validate` still refuses a document that breaks a rule, wherever it comes from.
- Easing exists in both languages. `tests/fixtures/easing.json` is checked by both test suites, so they cannot drift apart.
- Effects and transitions are shaders in the engine with parameters in `presets/*.json`. Looks, text styles and animations are only data and can be shared in packs.
