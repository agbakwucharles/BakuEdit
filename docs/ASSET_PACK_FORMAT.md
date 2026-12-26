# Asset pack format

A `.bakupack` is a ZIP file with sounds, color tables or presets, and the license of every file in it.

```
pack.json        description and complete list of the assets
LICENSES.txt     the same rights in readable form
music/…ogg
lut/…cube
preset/…json
```

The easiest way to make one is **Library → Packs → Build a pack**. It computes sizes, checksums, lengths and waveforms, and asks for author, source and license. Check a pack with:

```sh
cargo run --release -p bakuedit-engine --bin bakuedit-cli -- check my.bakupack
```

## pack.json

```json
{
  "format": "bakuedit-pack",
  "formatVersion": 1,
  "id": "rainy-days",
  "name": "Rainy days",
  "version": "1.0.0",
  "description": "Rain on different roofs",
  "author": "Ada Example",
  "assets": [
    {
      "id": "rainy-days-tin-roof",
      "name": "Tin roof",
      "kind": "ambience",
      "category": "Rain",
      "tags": ["calm"],
      "duration": 60.0,
      "format": "ogg",
      "size": 834211,
      "sha256": "…",
      "file": "ambience/tin-roof.ogg",
      "author": "Ada Example",
      "source": "Recorded by the author, May 2026",
      "license": { "id": "CC-BY-4.0", "url": "https://creativecommons.org/licenses/by/4.0/", "commercial": true, "redistribution": true, "attribution": "Tin roof by Ada Example, CC BY 4.0" }
    }
  ]
}
```

| Field | Rule |
| --- | --- |
| `id` | lower-case letters, digits and `-`, unique. Projects refer to it, so never reuse one for another file |
| `kind` | `music`, `sfx`, `ambience`, `transition`, `lut`, `preset` |
| `file` | relative path. Sounds: ogg, wav, mp3, flac, m4a. Color tables: cube. Presets: json |
| `moods`, `instruments`, `bpm`, `key`, `loudness` (LUFS) | optional, for search |
| `preview` | optional, coarse waveform with values from 0 to 99 |
| `license` | required. `redistribution: false` keeps the file out of project archives. `attribution` appears in the credits of a project |

## Presets

A preset is a JSON file with an appearance, a text style or an animation. It is only data:

```json
{ "format": "bakuedit-preset", "kind": "look", "name": "Soft noir", "body": { "effects": [], "grade": { "values": { "contrast": 0.2, "saturation": -1 } } } }
```

`kind` is `look`, `text` or `animation`. `body` may have `effects`, `grade`, `text`, `animations`, `keyframes` and `transform`, as in the [project format](PROJECT_FORMAT.md). It cannot refer to files. Color tables travel as their own asset.

## Checks on installation

Installing copies nothing into place until everything passed: only plain relative names, no links, no encrypted entries, only the file types above, at most 5000 files, 512 MB per file and 8 GB in total, no suspicious compression, all licenses present, and all SHA-256 checksums correct. Color tables and presets are read completely. Sizes are counted while unpacking, because the sizes that an archive states may be wrong.
