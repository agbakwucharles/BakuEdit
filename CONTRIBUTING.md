# Contributing

Bug reports, templates, presets, sounds and pull requests are welcome.

## Without changing the program

These are files that anybody can make in the app, check and share. Nobody has to accept them first.

| What | How | Format |
| --- | --- | --- |
| Template | Project menu → Save as a template | [TEMPLATE_FORMAT.md](docs/TEMPLATE_FORMAT.md) |
| Looks, text styles, animations | Library → Yours, then Packs → Build a pack | [ASSET_PACK_FORMAT.md](docs/ASSET_PACK_FORMAT.md) |
| Color tables, sounds | Packs → Build a pack | [ASSET_PACK_FORMAT.md](docs/ASSET_PACK_FORMAT.md) |

`bakuedit-cli check <files>` applies every rule that BakuEdit applies on installation.

To have something included in BakuEdit, open a pull request:

- **Templates** go into `scripts/build-templates.mjs`, then run `yarn templates`.
- **Animations, transitions, effects, filters and text styles** are entries in `presets/*.json`. Transitions and effects name a shader and its parameters. A new shader goes into `crates/engine/src/gpu/`.
- **Stickers** go into `scripts/build-stickers.mjs`.
- **Translations** are not possible yet: the texts are still in the components. See the [roadmap](docs/ROADMAP.md).

### Sounds

The sounds of the project are made by `crates/synth`, so their origin is beyond doubt. A recording can be accepted too if it comes with proof: who made it, when and how, and a license that allows commercial use and redistribution. We do not accept:

- sounds from other editors, games, films or streaming services,
- anything whose license is unclear or forbids redistribution,
- entries without a file,
- the claim that something is “copyright-free” or will never be flagged. Nobody can promise that.

## Rules that do not bend

1. **What you see is what you export.** Preview and export use the same code. If something cannot be exported, the user is told before.
2. **Nothing is faked.** Progress is measured, unfinished controls are disabled, and errors are shown.
3. **Nothing leaves the computer** unless the user starts it.
4. **Imported files are data.** They never run code.
5. **A cut stays where it is.** Positions are whole ticks. Edits are pure functions with tests.
6. **Work is not lost.** Files are replaced in one step, and long tasks can be cancelled.

## Pull requests

[docs/BUILDING.md](docs/BUILDING.md) explains the setup, and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) where code belongs. Run these first. CI runs the same checks.

```sh
yarn typecheck && yarn lint && yarn test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
yarn e2e
```

Add a test to a change of behavior. Say on which systems you ran it if you changed something about recording, graphics, sound or files. Keep each pull request to one subject.

By contributing you agree that your work is released under the MIT license, sounds under CC0 1.0, and that you follow the [code of conduct](CODE_OF_CONDUCT.md).
