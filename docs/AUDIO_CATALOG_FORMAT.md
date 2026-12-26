# Audio catalog format

A catalog tells BakuEdit which packs and sounds exist at a web address, so that they can be found and heard about before they are downloaded. The one of this project is [`catalogs/audio.json`](../catalogs/audio.json).

```json
{
  "format": "bakuedit-catalog",
  "formatVersion": 1,
  "name": "BakuEdit audio library",
  "updated": "2026-12-26",
  "packs": [{ "id": "rainy-days", "name": "Rainy days", "version": "1.0.0", "file": "rainy-days.bakupack", "size": 834990, "sha256": "…", "assetIds": ["rainy-days-tin-roof"] }],
  "assets": []
}
```

`assets` has the entries described in [ASSET_PACK_FORMAT.md](ASSET_PACK_FORMAT.md). `file` is relative to the address of the catalog: a sound at `ambience/tin-roof.ogg` can be downloaded alone, a pack as one file.

## Hosting one

Put the catalog, the packs and, for single downloads, the sounds into one folder of any static web server with HTTPS. Then enter the address of the catalog in **Settings → Library**. No address is set from the start, and BakuEdit asks a server only when you press the button for it.

## Downloads

Only HTTPS addresses are accepted, except on this computer for tests. A download that was interrupted continues where it stopped, if the server supports ranges. The file appears in the library only after its size and SHA-256 were correct. After that it is a local file, and projects that use it work offline.

## Updates

A pack with a higher `version` is offered as an update. Assets keep their `id`. Never publish other content under an existing `id`, because projects remember the checksum.

## Rebuilding the library

```sh
yarn audio     # writes release/audio, catalogs/audio.json, licenses/audio and docs/AUDIO_LICENSES.md
```

## Adding sounds

See [CONTRIBUTING.md](../CONTRIBUTING.md#sounds). In short: only work of your own or with a license that allows commercial use and redistribution, with its source and author. A catalog entry without a real file is not accepted.
