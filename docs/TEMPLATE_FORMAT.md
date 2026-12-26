# Template format

A `.bakutemplate` is a ZIP file with a normal project in which some media are slots and some texts are fields.

```
template.json
media/001.png    optional files that belong to the template
```

The easiest way to make one: build a project, then choose **Save as template** in the menu of the project. Pick which media become slots and which texts become fields, and export it as a file.

## template.json

```json
{
  "format": "bakuedit-template",
  "formatVersion": 1,
  "id": "city-weekend",
  "name": "City weekend",
  "description": "Eight fast shots with a title at the end",
  "category": "Travel",
  "tags": ["fast"],
  "author": "Ada Example",
  "version": "1.0.0",
  "license": "CC-BY-4.0",
  "poster": 705600000,
  "audio": { "categories": ["Upbeat"], "moods": ["happy"], "bpm": [110, 130] },
  "project": {}
}
```

| Field | Meaning |
| --- | --- |
| `id` | letters, digits, `-` and `_`, at most 80. A template with the same `id` replaces the installed one |
| `poster` | moment for the thumbnail, in ticks |
| `audio` | which music fits. BakuEdit suggests sounds from the library and does not add one by itself |
| `project` | a document in the [project format](PROJECT_FORMAT.md) |

In the project:

- **Slot**: an entry of `media` with `placeholder: "Your video"` and an empty `path`. Its `width`, `height` and `duration` describe what was there. Every clip that uses it gets the chosen file, cut to the same length.
- **Field**: a text clip with `field: "Title"`. The dialog asks for its content.
- **Library sound**: an entry with `asset`. Only the identifier travels, not the file.
- **Own file**: `path` starts with `media/`. Use only files that you may pass on.

A template needs at least one slot or field, a length above zero, an author, a version and a license.

## Checks

```sh
cargo run --release -p bakuedit-engine --bin bakuedit-cli -- check my.bakutemplate
```

This applies the same rules as an installation (see [the pack format](ASSET_PACK_FORMAT.md#checks-on-installation)) and also draws five frames without a warning. Templates cannot contain scripts or commands. Names in them are only looked up in lists.

## Built-in templates

They are described in `scripts/build-templates.mjs`, which writes `templates/builtin.json`:

```sh
yarn templates
cargo run --release -p bakuedit-engine --bin bakuedit-cli -- export-templates out 3
```

The second command exports a video of each one and compares its length with the plan.
