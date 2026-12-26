# Status

What works, how it was checked, and what is open. Update this page together with the code.

Last check: 26 December 2026, version 0.1.0, on one computer: Apple M2, 16 GB, macOS 27.3, FFmpeg 9.0.2.

**Verified** means that an automated test or a run of the real program showed it on that computer. **Built** means that the code exists and is used by the interface, but no test covers it completely. **Open** is missing.

## Ready for a release?

Not as a finished product for everyone. As a preview for macOS on Apple Silicon: yes, after a person has worked with it and listened to the music.

| Before a public release | State |
| --- | --- |
| App and disk image build on macOS, Apple Silicon | Verified |
| App starts, opens a project from outside, shows it, quits | Verified |
| Tests, lint, formats, advisories and licenses | Verified on this computer |
| Workflows on GitHub | Written, never run |
| Windows and Linux | Set up, never built or started |
| macOS on Intel | Set up, never built |
| Signing and notarization | Not done. Gatekeeper rejects the app |
| A person tested the editor by hand | Not done |
| A person listened to the sounds | Not done. A program checked them |
| Address for downloading packs | None |

## Checklist

| Area | State | Notes |
| --- | --- | --- |
| Import, metadata, thumbnails, waveforms, duplicates | Verified | Tests: MP4, M4V, MOV, MKV, AVI, MPEG, WebM, GIF, PNG, JPEG, BMP, TIFF, MP3, WAV, AAC, FLAC, OGG, M4A. WebP is skipped because this FFmpeg cannot write it. SVG is tested with the stickers |
| Missing files, relinking | Verified | |
| Proxies | Verified | |
| HDR recordings | Verified | HLG and PQ are converted to Rec. 709. Tested with generated files, not with a phone recording |
| Split, trim, ripple, slip, slide, move, groups, links, compound clips | Verified | Also with thousands of random edits |
| Undo, redo, clipboard, shortcuts | Verified | 200 steps. Shortcuts can be changed |
| Speed, ramps, reverse, freeze | Verified | |
| Transform, crop, corners, layouts, blur background, blend modes | Verified | The frame drawn by the engine is compared |
| Keyframes, easing, curve editor | Verified | Both implementations against one table |
| Animations, transitions, effects, filters | Verified | Every preset is drawn and must change the picture |
| Color controls, curves, `.cube` tables | Verified | |
| Text, fonts, letter, word and line animation | Verified | Right-to-left and complex scripts are not tested |
| Masks, green screen | Verified | |
| Mixer, fades, equalizer, compressor, limiter, ducking, pitch | Verified | Measured in the exported sound |
| Beat detection | Verified | With generated music |
| Playback | Verified | Order of frames, and no dropped frames in the short test |
| Export: H.264, H.265, VP9, AV1, ProRes, GIF, PNG, sound files | Verified | Size, frame rate, length and colors read back from the file. Which codecs exist depends on FFmpeg |
| Hardware encoding | Verified for VideoToolbox | NVENC, Quick Sync, AMF and VA-API are built, never tried |
| Queue, cancel, estimate, log, history | Verified | |
| Subtitles SRT and VTT, burned in or as a track | Verified | |
| Captions with Whisper | Verified | With the smallest model: speech with music and a pause in English (all words found) and German (91 %), spoken by the computer. whisper.cpp has to be installed |
| Background removal | Verified | For a photo and a moving subject in a video. It fails when the subject fills the whole picture, such as an extreme close-up. Slow for long videos |
| Tracking, stabilizing, scenes, silence | Verified | With generated video |
| Reframing for another shape | Verified in part | Finding the subject is tested with one photo. It needs the U²-Net model |
| Voice-over, screen and camera recording | Built | Not tried with a real recording. Wayland and system sound are open |
| Library, search, favorites, listening | Verified | |
| Packs: build, install, remove, damage, presets, color tables | Verified | |
| Online library: resume, checksum, updates | Verified | Against a server in the test. No public one exists |
| Templates: 30 built in, make, share, use | Verified | A video was exported from every one |
| Save, autosave, recovery, backups, archives | Verified | Also after the program was killed |
| Quitting from the menu, the Dock or by logging out | Verified | Asks when there are unsaved changes. Tested with the quit message that the Dock sends |
| Settings | Verified in part | Every page was looked at |
| Keyboard use, labels, contrast, larger text, less motion | Built | Not tested with a screen reader |
| Other languages | Open | The choice is disabled |
| Cached rendering of complex parts | Open | Lower preview resolution and proxies help |
| HDR export, 10-bit processing | Open | |
| Automatic updates | Open on purpose | The settings link to the releases |

## Differences from the first plan

- **No Web Audio API and no `<video>` element.** Sound is mixed in Rust and played directly, so that preview and export sound the same.
- **FFmpeg is not included.** People install it. This avoids questions about its license and patents.
- **Captions need whisper.cpp from the user**, for the same reason and to use the graphics of each system.

## Tests

| Command | Result |
| --- | --- |
| `yarn test` | 60 passed, and 5 speed measurements that run only with `yarn bench` |
| `cargo test --workspace` | 63 passed |
| Four tests with real models | passed with U²-Net small and Whisper tiny. Without the models they do nothing |
| `yarn e2e` | 13 steps passed. No errors in the console, no connection to other computers |
| `bakuedit-cli export-templates` | 30 of 30 |
| `cargo clippy`, `yarn lint`, `yarn typecheck`, `cargo fmt --check` | clean |
| `cargo deny check`, `yarn audit` | clean |

## Speed

Measured with `bakuedit-cli bench` and `yarn bench`. Both make their own material, so anyone can repeat them. The test videos have only one key frame every 8 seconds, which is the worst case for jumping.

| Measurement | Result |
| --- | --- |
| Start the engine | 52 ms |
| List a library of 366 sounds | 3.6 ms |
| List 30 templates | 1.8 ms |
| Draw the cover of a template | 76 ms |
| Export 1080p, one clip (libx264) | 69 frames/s |
| Export 1080p, one clip (h264_videotoolbox) | 121 frames/s |
| Export 1080p, two layers with effects and a title (h264_videotoolbox) | 91 frames/s |
| Export 4K, one clip (h264_videotoolbox) | 34 frames/s |
| Preview 540p of 1080p media, forward | 2.3 ms per frame |
| Preview 540p of 1080p media, jump (median) | 128 ms |
| Preview 540p with effects, forward | 3.8 ms per frame |
| Preview 540p with effects, jump (median) | 273 ms |
| Preview 540p of 4K media, forward | 5.5 ms per frame |
| Preview 540p of 4K media, jump (median) | 360 ms |
| Open a project with 2000 clips (1.2 MB) | 22.2 ms |
| Preview 540p, 8 stacked videos among 2000 clips | 6.7 ms per frame |
| Edits in a project with 2000 clips | 1 to 4 ms |
| Background removal, first picture | about 1 s |
| Start of the app until it can be used | about 0.4 s |
| Memory of the app after opening a small project | 130 MB, without the processes of the system for the window |

## Sound library

| Kind | Sounds | Goal |
| --- | --- | --- |
| Music | 108 | 100 |
| Effects | 202 | 200 |
| Ambience | 30 | 30 |
| Transitions | 26 | 25 |

All 366 have a license record in `licenses/audio/` with origin, author and checksum. A program checked that each file can be decoded, is not silent, does not clip, and loops cleanly where it should. That says nothing about whether the music is good. Some titles name real things, such as “Applause”, but the sound is synthesized.

## Next steps

1. Work with the app on a real project, record a voice-over and the screen, and listen to the music.
2. Create the repository on GitHub, push, and let the workflows run. Expect to fix things on Windows and Linux.
3. Try the installers on real Windows and Linux computers.
4. Decide on certificates for signing.
5. Publish the packs with a release and enter their address as an example in the documentation.
