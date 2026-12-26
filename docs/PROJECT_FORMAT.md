# Project format

A `.bakuedit` file is one JSON document in UTF-8. Its types are in [`src/types/project.ts`](../src/types/project.ts) and [`crates/engine/src/model.rs`](../crates/engine/src/model.rs).

```json
{
  "format": "bakuedit",
  "version": 1,
  "id": "0b9c…",
  "name": "Summer trip",
  "createdAt": "2026-12-26T08:00:00Z",
  "modifiedAt": "2026-12-26T09:30:00Z",
  "settings": { "width": 1920, "height": 1080, "fps": { "num": 30, "den": 1 }, "background": "#000000", "masterVolume": 1, "limiter": true },
  "media": [],
  "sequences": [{ "id": "main", "name": "Main", "tracks": [] }],
  "root": "main"
}
```

Fields with their standard value may be missing. A `version` that is newer than the app is refused, so nothing is lost by saving with an older app.

## Units

| Value | Unit |
| --- | --- |
| `start`, `duration`, `sourceIn`, keyframe `t`, `fadeIn`, … | ticks, 705,600,000 per second |
| `fps` | fraction, `30000/1001` for 29.97 |
| `transform.x`, `transform.y` | share of the canvas width and height, 0 is the center |
| `transform.cropL` … | share of the source, 0 to 1 |
| text `size`, shape `w` and `h` | share of the canvas height |
| text `outline`, `shadow`, `padding`, `radius` | share of the text size |
| `rotation`, `angle` | degrees, clockwise |
| `volume` | factor, 1 is unchanged. `gainDb` is in decibels |
| colors | `#rrggbb` or `#rrggbbaa` |

## Media

Each file that the project uses. `path` is absolute and `relPath` is relative to the project file. When a file has moved, BakuEdit looks at `relPath` and next to the project, and compares `size` and `fingerprint` (a checksum of parts of the file). If it cannot be found, the project opens with the clip marked as missing.

`asset` records the identifier, checksum, license and author of something from the library. `placeholder` marks a slot in a template.

## Sequences, tracks and clips

`root` names the main sequence. The others are compound clips, and none may contain itself. Tracks are stored from bottom to top. Clips on one track never overlap.

A clip has a `kind`: `media`, `text`, `caption`, `shape`, `solid`, `adjustment` or `sequence`. `link` joins picture and sound of one recording, `group` joins any clips. Important parts:

- `speed`, `ramp`, `reversed`, `freeze`: how source time follows timeline time. Points of `ramp` lie at a share of the clip from 0 to 1.
- `keyframes`: a list per property, such as `x`, `scale`, `opacity`, `volume` or `effect.<id>.<parameter>`. `t` counts from the start of the clip, `e` is an easing name or four numbers of a cubic Bézier curve, valid until the next keyframe.
- `animations`: `in`, `out` and `loop`, by the name of a preset. An animation that is not built in carries its own curves in `props`.
- `transitionIn`: the transition from the clip that ends where this one starts, or from nothing. `transitionOut` ends into nothing.
- `grade`: amounts in `values`, a filter, a color table in `lut`, and `curves` with points from 0 to 1 for `master`, `r`, `g` and `b`.
- `effects`, `masks`, `chroma`, `cutout`, `blend`, `backdrop`, `text`, `shape`, `audio`.

## What is checked on opening

Canvas from 16 to 8192 pixels, valid frame rate, unique identifiers, possible positions and speeds, sorted keyframes, no overlaps, existing references, no compound clip inside itself. A file that breaks a rule is refused with a reason. A project never contains scripts, and names of effects, animations and transitions are only looked up in lists.

## Saving

BakuEdit writes a temporary file, flushes it to disk and renames it. The previous version goes to the backups, which are listed in the project settings. Unsaved work is stored by autosave outside of the project folder and offered after a crash.

## Archives

A `.bakuarchive` is a ZIP file with `project.json` and the media in `media/`. Library sounds whose license forbids passing them on are left out and listed when the archive is made. On another computer they have to be installed from their pack.
