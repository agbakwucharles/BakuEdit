# Security policy

## Report a vulnerability

Please do not open a public issue. Use **Security → Report a vulnerability** on the GitHub repository, which starts a private conversation with the maintainers. Include the version, the system, the steps, and a file that shows the problem if there is one.

Fixes go into the latest release. Older versions are not patched.

## Files from other people

Media, projects, templates, packs, fonts, color tables and models are treated as untrusted.

| Area | Approach |
| --- | --- |
| Interface | The window may call BakuEdit's own command, show the file dialogs of the system, open HTTPS links in the browser, show a file in its folder, and change its title. It has no shell, no general file access and no network access. A content security policy blocks remote code, frames and connections. |
| Requests | Each one is a typed message. Unknown commands and unknown fields are refused. |
| Archives | Packs, templates and project archives are checked before anything is unpacked: only plain relative names, no links, no encrypted entries, only known file types, limits for number, size and compression. Sizes are counted while unpacking. |
| Projects and templates | Data only. They cannot contain scripts or commands. Names of effects and animations are looked up in lists. Media outside of the project is only opened as media. |
| FFmpeg | Started directly with a list of arguments, never through a shell. Only the file protocol and a list of formats are allowed, so that a playlist cannot fetch addresses or read other files. It runs as a separate process. |
| SVG | Drawn by a Rust library without scripts. External files and addresses are not loaded. |
| Downloads | Only HTTPS. Size and SHA-256 are checked before a file is used. The checksums of the models are part of the app. |
| Saving | Written to a temporary file and renamed, so a crash cannot leave half a project. |

## Network

BakuEdit makes no connection on its own. There is no telemetry, no account, no check for updates, and media is never uploaded. A connection is made only in these cases, each started by you:

1. **An online library**, when you entered an address in the settings and press the button to look for packs, or download one.
2. **A model for captions or background removal**, when you install it in the settings. The addresses are huggingface.co and github.com. You can also download the file yourself and import it.
3. **A link**, which opens in your browser.

## Known limits

- FFmpeg and whisper.cpp are programs that you installed. BakuEdit cannot fix weaknesses in them, so keep them up to date.
- The engine reads and writes the paths that the interface names. If someone managed to run code in the window despite the content security policy, that code could use the same requests as the interface.
- Projects, recordings and caches are not encrypted. Use full-disk encryption if that matters to you.
- Release files are not signed or notarized yet. Compare them with `SHA256SUMS.txt`.
- On Linux the app uses GTK 3 through Tauri. Its Rust bindings are no longer maintained. No vulnerability that affects BakuEdit is known in them.
