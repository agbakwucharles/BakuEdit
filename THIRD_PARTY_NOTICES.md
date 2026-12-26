# Third-party notices

BakuEdit itself is under the [MIT License](LICENSE). It contains or uses the following work of others.

## Libraries

About 480 Rust crates and 80 npm packages are compiled into the app. Their licenses are permissive (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, CC0-1.0 and similar), with one exception: five crates from the Servo project are under the Mozilla Public License 2.0, used unmodified, with their source on [crates.io](https://crates.io). Crates with a choice of licenses that includes the GPL or LGPL are used under the other license.

The full list with every license text belongs to each release as `THIRD_PARTY_LICENSES.txt`. Create it for the current state with:

```sh
node scripts/licenses.mjs > THIRD_PARTY_LICENSES.txt
```

The larger ones: Tauri, wgpu, tract, cosmic-text, resvg, cpal, SQLite (public domain), React, Radix UI, Zustand, Immer, Tailwind CSS, and the icons of Lucide (ISC).

## Fonts

These fonts are in the app under the [SIL Open Font License 1.1](https://openfontlicense.org). The license text of each one is next to it in `assets/fonts/`.

| Font | Copyright |
| --- | --- |
| Anton | Copyright 2020 The Anton Project Authors (https://github.com/googlefonts/AntonFont.git) |
| Inter | Copyright 2020 The Inter Project Authors (https://github.com/rsms/inter) |
| JetBrainsMono | Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono) |
| Oswald | Copyright 2016 The Oswald Project Authors (https://github.com/googlefonts/OswaldFont) |
| Pacifico | Copyright 2018 The Pacifico Project Authors (https://github.com/googlefonts/Pacifico) |
| PlayfairDisplay | Copyright 2017 The Playfair Display Project Authors (https://github.com/clauseggers/Playfair-Display), with Reserved Font Name "Playfair Display" |

## FFmpeg

BakuEdit starts the programs `ffmpeg` and `ffprobe` that are installed on the computer. They are not part of BakuEdit and are not passed on with it. [FFmpeg](https://ffmpeg.org) is under the LGPL 2.1 or later, or under the GPL when it was built with GPL parts such as x264. Some formats (H.264, H.265, AAC) are covered by patents in some countries.

## Programs and models for the local AI features

None of these come with the app. The models are downloaded only when somebody agrees to it in the settings.

| Name | Use | License |
| --- | --- | --- |
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp), installed by the user | Captions | MIT |
| Whisper models by OpenAI, converted by whisper.cpp | Captions | MIT |
| [U²-Net](https://github.com/xuebinqin/U-2-Net) small, ONNX file of [rembg](https://github.com/danielgatis/rembg) | Background removal | Apache-2.0 |

## Sounds, templates and stickers

They were made for BakuEdit and contain no work of others. The sounds are under CC0 1.0 (see [docs/AUDIO_LICENSES.md](docs/AUDIO_LICENSES.md)), the templates and stickers under the MIT License.
