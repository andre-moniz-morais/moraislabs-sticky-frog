<div align="center">

<img src="assets/sticky-frog.png" alt="Sticky Frog" width="128" height="128">

# Sticky Frog

**Lightweight, keyboard-friendly sticky notes for Windows.**
Native Rust + Win32 + RichEdit: no Electron, no webview, no runtime.

[![Build & Release](https://github.com/andre-moniz-morais/moraislabs-sticky-frog/actions/workflows/build.yml/badge.svg)](https://github.com/andre-moniz-morais/moraislabs-sticky-frog/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/andre-moniz-morais/moraislabs-sticky-frog?label=download&color=4cb648)](https://github.com/andre-moniz-morais/moraislabs-sticky-frog/releases/latest)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4)
![Made with Rust](https://img.shields.io/badge/made%20with-Rust-dea584)

**[⬇ Download the latest version](https://github.com/andre-moniz-morais/moraislabs-sticky-frog/releases/latest)**

</div>

---

## Why this exists

I use sticky notes all day, and the built-in Windows Sticky Notes app kept getting in my way:

- **No common shortcuts.** There's no Tab indentation, no moving lines, none of the habits you build in a code editor.
- **No indentation.** You can't nest a sub-task under a task.
- **One text size.** You can't make a heading bigger or a note smaller.
- **No "always on top".** The note you need disappears behind the window you're working in.

It's also surprisingly heavy for what it does. In my measurements, Sticky Frog uses
**about 3 MB of RAM, around 10% of the native app's ~30 MB**.

So I built the sticky notes app I actually wanted: small, fast, and driven by the keyboard.

| | Windows Sticky Notes | Sticky Frog |
|---|:---:|:---:|
| Always on top | ❌ | ✅ |
| Tab / Shift+Tab indentation | ❌ | ✅ |
| Code-editor shortcuts (move/duplicate/delete line…) | ❌ | ✅ |
| Different text sizes (`Ctrl +` / `Ctrl -`) | ❌ | ✅ |
| Links between notes | ❌ | ✅ |
| Memory usage | ~30 MB | **~3 MB** |

## Features

- 🪟 **Multiple notes in one tiny process**, with a tray icon to show, open or create notes.
- 📌 **Always on top**, per note (pin button or `Ctrl+Shift+T`).
- 🎨 **11 background colours**, including two dark ones.
- ✍️ **Rich text**: bold, italic, underline, strikethrough and text size.
- 📋 **Bulleted and numbered lists**, plus **checkboxes**. Click ☐ to tick a task off and strike it through.
- ⌨️ **Code-editor shortcuts**: Tab/Shift+Tab on one or several lines, auto-indent on Enter, move, duplicate and delete lines.
- 🔗 **Links between notes**: type `/`, start typing a note's name and press Enter. Clicking the link opens that note. If you rename the note, every link to it updates.
- 🖼️ **Images**: paste them with `Ctrl+V` or insert a file. They're scaled to fit the note.
- 😀 **Emoji** with the Windows emoji panel (`Win + .`), rendered in colour.
- 💾 **Automatic offline saving**: every change is written to disk within a second, with no account and no cloud.
- 🔤 **Montserrat** font, bundled with the app.
- 🚀 Optional **start with Windows**, and a single instance.

## Download & install

1. Download `StickyFrog-<version>-windows-x64.exe` from the
   **[latest release](https://github.com/andre-moniz-morais/moraislabs-sticky-frog/releases/latest)**.
2. Put it anywhere you like (for example `%LOCALAPPDATA%\Programs\StickyFrog`) and run it.
   There's no installer and it doesn't need admin rights.
3. Optional: right-click the frog in the tray and choose **Iniciar com o Windows** (start with Windows).

> **Windows SmartScreen:** the executable isn't code-signed yet, so Windows may show
> *"Windows protected your PC"*. Click **More info → Run anyway**. Every release ships a
> `.sha256` file if you want to verify the download.

> **Language:** the interface (menus and dialogs) is currently in Portuguese (pt-PT).

Requires Windows 10 or 11 (64-bit).

## Keyboard shortcuts

**Formatting**

| Shortcut | Action |
|---|---|
| `Ctrl+B` / `Ctrl+I` / `Ctrl+U` | Bold / italic / underline |
| `Ctrl+T` or `Ctrl+Shift+X` | Strikethrough |
| `Ctrl +` / `Ctrl -` | Bigger / smaller text |
| `Ctrl+Shift+L` or `Ctrl+Shift+8` | Bulleted list |
| `Ctrl+Shift+7` | Numbered list |
| `Ctrl+Shift+9` | Checkbox |
| `Ctrl+Shift+I` | Insert image |
| `Ctrl+Shift+V` | Paste as plain text |

**Code-editor style**

| Shortcut | Action |
|---|---|
| `Tab` / `Shift+Tab` | Indent / outdent (works on several lines and changes list level) |
| `Ctrl+]` / `Ctrl+[` | Indent / outdent |
| `Enter` | Keeps indentation, continues lists and checkboxes; on an empty item it ends the list |
| `Alt+↑` / `Alt+↓` | Move line(s) |
| `Shift+Alt+↑` / `Shift+Alt+↓` | Duplicate line(s) |
| `Ctrl+Shift+K` | Delete line(s) |
| `Ctrl+L` | Select line |
| `Ctrl+Enter` / `Ctrl+Shift+Enter` | New line below / above |

**Quick typing (at the start of a line)**

| Type | Result |
|---|---|
| `- ` or `* ` | Bulleted list |
| `1. ` | Numbered list |
| `[] ` / `[x] ` | Unchecked / checked checkbox |
| `/name` | Link to another note (`↑` `↓` and `Enter` to pick) |

**Notes**

| Shortcut | Action |
|---|---|
| `Ctrl+N` | New note |
| `Ctrl+W` | Close note (it's kept and can be reopened from the tray) |
| `Ctrl+S` | Save now |
| `F2` or double-click the title | Rename note |
| `Ctrl+Shift+T` | Toggle always on top |

## Where your notes live

```
%APPDATA%\StickyFrog\notes.json      metadata: name, colour, position, always-on-top
%APPDATA%\StickyFrog\notes\<id>.rtf  one RTF file per note (images included)
%APPDATA%\StickyFrog\crash.log       only created if the app ever crashes
```

Each write goes to a temporary file first, which then replaces the old one, so a crash or
power cut can't leave a half-written note. Notes are plain RTF files, so WordPad or Word can
open them too.

On first run, the app installs the bundled Montserrat font for the current user only, in
`%LOCALAPPDATA%\Microsoft\Windows\Fonts`. No admin rights are needed.

## How it stays small

- **One process, native controls.** Every note is a Win32 window with the RichEdit control
  that ships with Windows (`msftedit.dll`). There's no browser engine and no UI framework.
- **Closed notes cost nothing.** Closing a note destroys its window. Its text stays on disk
  until you open it again.
- **Small release build**: size-optimised, LTO, `panic = "abort"` and stripped symbols.

## Building from source

You need [Rust](https://rustup.rs) and the **Visual Studio Build Tools** with the
*Desktop development with C++* workload. That workload includes the Windows SDK, whose
`rc.exe` embeds the icon.

```powershell
git clone https://github.com/andre-moniz-morais/moraislabs-sticky-frog
cd moraislabs-sticky-frog
cargo build --release
# -> target\release\sticky-frog.exe
```

Run the unit tests with `cargo test`.

### Releases

[`.github/workflows/build.yml`](.github/workflows/build.yml) builds and tests the app on
every push and pull request. When a push to `main` carries a version that hasn't been
released yet, the workflow publishes a GitHub release (`v<version>`) with the executable
and its SHA-256 checksum. **To ship a new version, bump `version` in `Cargo.toml` and push
to `main`.**

## Project structure

```
build.rs        embeds the icon, manifest and version info into the .exe
assets/         icon, application manifest and the Montserrat font
src/main.rs     entry point
src/app.rs      global state, tray icon, message loop, shortcuts, start with Windows
src/note.rs     note window: title bar, toolbar, menus, colours, autosave, paste, links
src/editor.rs   editing commands: lists, checkboxes, indentation, lines, images, links, text size
src/popup.rs    the "/" autocomplete popup for links between notes
src/fonts.rs    per-user install of the bundled font
src/rich.rs     RichEdit bindings (structs, messages, RTF streams)
src/store.rs    storage (JSON + RTF) and note names (slugs)
```

## Credits

- [Montserrat](https://github.com/JulietaUla/Montserrat) by Julieta Ulanovsky and contributors,
  under the SIL Open Font License 1.1 (see [`assets/fonts/OFL.txt`](assets/fonts/OFL.txt)).
- Built by [MoraisLabs](https://github.com/andre-moniz-morais).
