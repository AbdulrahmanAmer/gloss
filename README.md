# Gloss

A fast, native Markdown reader, editor and explainer for Windows, written in Rust, with Claude in the margin.

![Gloss showing a Markdown file with its outline](docs/screenshots/reader.png)

## What it does

- **Reads.** CommonMark and GitHub Markdown: tables (a wide table scrolls sideways in its own frame), task lists, code with syntax colours, footnotes, alerts, front matter, pictures. An outline, find with every match marked, section folding, one-section focus, marks that stay on a passage, light and dark colours, text size and column width.
- **Edits.** A source editor with the result beside it, undo and redo, find and replace. It asks before it loses unsaved text, and when the file changes on disk.
- **Explains.** *Ask Claude* is a talk about the open file; each answer names the sections it used, and pressing a name goes there. *Explain file* and *Explain section* give a guided tour: Claude walks through the file step by step, colours the claims and terms, underlines, points, draws arrows from one phrase to another, zooms into a section, and speaks each step aloud.
- **Speaks in a human-sounding voice** made on your own computer (the Phonon 31m model). When the voice files are missing it uses the Windows voice.
- **Scores.** 0 to 100 in four parts, with the line and the reason for every point taken off. No AI is used for the score: the same file always gets the same report.
- **Exports.** PDF with selectable text, and a single HTML page.
- **Starts fast.** On the laptop it was written on, a 10 KB file is on screen in about 0.2 s and a 2 MB file in about 0.4 s.

![A tour step: coloured phrases, an underline, a pointer and an arrow, with the spoken text beside the page](docs/screenshots/tour.png)

## How to install and run

### What you need

| Need | Detail |
|---|---|
| Windows 11, 64-bit | Built and tested on Windows 11. Windows 10 is untested. Gloss does not run on macOS or Linux. |
| A processor with AVX2 | About 2013 or newer. The speech model needs it; see *Problems* for older processors. |
| Git | To get the code. |
| Rust, through [rustup](https://rustup.rs) | The exact version (1.99.1) is pinned in `rust-toolchain.toml`; rustup installs it by itself on the first build. |
| Visual Studio Build Tools 2022 with "Desktop development with C++" | Rust on Windows needs its libraries and the Windows SDK, and some packages compile C code with its compiler. |
| Internet for the first build | Packages from crates.io, the Rune toolkit from GitHub, and the voice model (64.5 MB) from Hugging Face. |
| For the Claude features only: [Claude Code](https://claude.com/claude-code) | The `claude` program, installed and signed in. See *Claude* below. |

There is no ready-made download yet: you build Gloss from this code.

### Install (the usual way)

Open PowerShell and run:

```powershell
git clone https://github.com/AbdulrahmanAmer/gloss.git
cd gloss
powershell -NoProfile -ExecutionPolicy Bypass -File tools\install.ps1
```

`tools\install.ps1` does these things, all for your Windows user only (no administrator rights):

1. **Builds** Gloss with `cargo build --release --workspace`. The first build is long (about 37 minutes on the laptop this was written on); later builds take about half a minute.
2. **Copies** `gloss.exe` and `gloss-pdf.exe` (the PDF helper) to `%LOCALAPPDATA%\Programs\Gloss`.
3. **Gets the human voice.** It runs `tools\get-voice.ps1`, which downloads `model.q8.gguf` from a pinned commit of [gradium/phonon-31m-en](https://huggingface.co/gradium/phonon-31m-en), checks all four voice files against `assets\voice\SHA256SUMS`, and then copies them to `%LOCALAPPDATA%\Programs\Gloss\voice`. If this step fails the script prints `NO HUMAN VOICE`, goes on, and Gloss speaks in the Windows voice.
4. **Adds a Start menu entry** named Gloss.
5. **Makes Gloss the program for `.md` and `.markdown` files.** It writes the file type under `HKEY_CURRENT_USER` and removes your earlier "Open with" choice for these two types, because Windows does not let a program overwrite that choice. If you do not want this, use *Run without installing* below.

At the end it prints which program Windows will now start for `.md`. Run the script again at any time to install a newer build; `-SkipBuild` installs what is already built.

If a double-click still opens another program: right-click a `.md` file, choose **Open with**, **Choose another app**, **Gloss**, **Always**.

### Run without installing

```powershell
git clone https://github.com/AbdulrahmanAmer/gloss.git
cd gloss
cargo build --release --workspace
target\release\gloss.exe fixtures\every-element.md
```

Always build with `--workspace`: it builds `gloss-pdf.exe` too, which must sit beside `gloss.exe` for PDF export.

For the human voice in this mode, put the voice folder beside the exe:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\get-voice.ps1
Copy-Item assets\voice target\release\voice -Recurse
```

### Open a file

- Double-click a `.md` file (after the install), or start Gloss from the Start menu and press **Ctrl+O**.
- Drop a file on the Gloss window.
- From a terminal. The install folder is not put on `PATH`, so give the full path:

```powershell
& "$env:LOCALAPPDATA\Programs\Gloss\gloss.exe" notes.md
& "$env:LOCALAPPDATA\Programs\Gloss\gloss.exe" --line 40 notes.md    # open at line 40
```

Each file gets its own window.

### Use it without a window

| Command | What it does |
|---|---|
| `gloss --score <file.md> --out <report.md>` | Writes the score report as Markdown. |
| `gloss --pdf <file.md> <out.pdf>` | Writes the PDF. |
| `gloss --html <file.md> <out.html>` | Writes the file as one HTML page. |
| `gloss --say <text file>` | Speaks the text in the human voice and returns when it has finished. |
| `gloss --say <text file> <out.wav>` | Writes the speech to a WAV file, with no sound, and prints how long it took. |

Gloss is a window program, so a terminal does not show what it prints unless you pipe it, for example `... --score notes.md | Out-Host`.

### In the window

The buttons along the top are Find, One section, Mark, Edit, Save, Score, Explain file, Explain section, Ask Claude, PDF and Keys. Everything also has a key; **F1** shows the list inside the program.

| Key | What it does |
|---|---|
| Ctrl+O | Open a file |
| Ctrl+N | New file |
| Ctrl+W | Close the window |
| Ctrl+F | Find in this file |
| Enter or F3 | Next match |
| Shift+F3 | Previous match |
| Alt+Down / Alt+Up | Next / previous section |
| Alt+Left / Alt+Right | Back to the file you came from / forward again |
| Page Down, Page Up, Home, End | Move through the file while you read |
| Ctrl+B | Show or hide the outline (while you edit: bold; use Ctrl+Shift+B for the outline) |
| Ctrl+. | Show only the section you are in, larger. Again: the whole file |
| F4 / Shift+F4 | Fold the section you are in / open every folded section |
| Ctrl+H | Mark the selected words. Again on the same words: remove the mark |
| Ctrl+= / Ctrl+- / Ctrl+0 | Larger / smaller / normal text |
| Ctrl+] / Ctrl+[ | Wider / narrower text column |
| F9 | Colours: like Windows, light, dark |
| F11 | Full screen |
| Ctrl+E | Edit the file with the result beside it. Again: read only |
| Ctrl+S | Save |
| Ctrl+Z / Ctrl+Y | Undo / redo, while you edit |
| Ctrl+I, Ctrl+L, Ctrl+1..3 | Italic, link, heading level 1 to 3, while you edit |
| Ctrl+R | Replace, while you edit |
| F8 | Score this file |
| Ctrl+K | Ask Claude about this file |
| F5 / Shift+F5 | Explain the file / only the section you are in: a spoken tour, step by step |
| F7 / Shift+F7 | Next / previous step of the tour |
| Ctrl+P | Save as PDF |
| Ctrl+Shift+E | Save as an HTML page |
| Ctrl+Shift+P | Every command, by name |
| F1 | The list of keys |
| Esc | Close what is open; stop an answer; end a tour |

During a tour the panel on the right has **Back**, **Next**, **End tour**, **Say it again**, and a switch for the voice.

### Claude

The Claude features (Ask Claude, Explain file, Explain section) run through the `claude` program of Claude Code, with your own Claude account. Gloss holds no API key.

1. Install Claude Code and run `claude` once in a terminal to sign in.
2. Gloss looks for `claude.exe` in `%USERPROFILE%\.local\bin` first, then in every folder on `PATH`.
3. In the talk panel you choose the model: Opus 5.5 (the default), Fable 5.2, Sonnet 5.5 or Haiku 5.5.

Without Claude, or when it is signed out, Gloss says so in plain words and everything else still works: reading, editing, the score, PDF and HTML.

### What leaves your computer

- **Claude features:** the text of the open file and your questions go to Claude through the `claude` program, under your account.
- **Pictures with a web address** in a file are fetched from that address.
- **Nothing else while it runs.** Speech is made on your computer. The score, the PDF and the HTML page are made on your computer.

Gloss keeps its settings and what it remembers about your files in `%APPDATA%\Gloss`.

### Update

```powershell
git pull
powershell -NoProfile -ExecutionPolicy Bypass -File tools\install.ps1
```

### Remove

There is no uninstaller yet. The installer creates only these, and you can delete them by hand:

- the folder `%LOCALAPPDATA%\Programs\Gloss`
- the shortcut `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Gloss.lnk`
- the registry keys `HKCU\Software\Classes\Gloss.Markdown`, `HKCU\Software\Classes\Applications\gloss.exe` and `HKCU\Software\Gloss`
- the value `Gloss` under `HKCU\Software\RegisteredApplications`
- under `HKCU\Software\Classes\.md` and `...\.markdown`: the default value `Gloss.Markdown` and the same name under `OpenWithProgids`

Gloss itself creates `%APPDATA%\Gloss` (settings). Afterwards choose another program for `.md` in Windows Settings, Apps, Default apps.

### Problems

| What you see | What to do |
|---|---|
| `gloss.exe` does not start on an older processor | The build asks for AVX2. Remove the `rustflags` line in `.cargo\config.toml` and build again. The human voice is then slower than it plays; remove the `voice` folder beside `gloss.exe` to use the Windows voice. |
| The installer prints `NO HUMAN VOICE` | Run `tools\get-voice.ps1` by itself to see which file failed (`MISMATCH` or a download error), then `tools\install.ps1 -SkipBuild`. |
| Gloss says Claude is missing or signed out | Install Claude Code, run `claude` once and sign in, then press **Try again** in Gloss. |
| The voice pauses in the middle of a sentence | The processor is busy with other work. Speech is made while it plays; this is a known limit. |
| PDF export fails when you run from `target\release` | `gloss-pdf.exe` is missing beside `gloss.exe`: build with `--workspace`. |

## Known limits

- Windows only.
- The human voice is English, one voice, with no pace setting yet.
- Maths (LaTeX) is shown as its source. HTML inside Markdown is limited to a small set of tags; other HTML is shown as text.
- Mermaid diagrams are drawn by the Rune toolkit; no Gloss test covers them yet. A type it cannot draw is shown as its source, and the PDF does not draw Mermaid.

## Work on the code

```powershell
cargo test --release --workspace
cargo clippy --release --workspace --all-targets
```

The window tests drive the real state and view without a screen. Tests that play sound, use the network or call Claude are marked `ignore` and run by hand.

| Folder | What is in it |
|---|---|
| `src` | The window: state (`app.rs`), view (`ui.rs`), the tour (`teach.rs`), the talk (`chat.rs`), the voices (`voice.rs`, `speak.rs`) |
| `crates/core` | Parsing, the score, the tour plan, the Claude session, settings |
| `crates/pdf` | `gloss-pdf.exe` |
| `tests`, `fixtures` | Tests and the Markdown files they open |
| `tools` | PowerShell: install, voice download, and the scripts that measure and photograph the real window |
| `assets` | The icon and the voice files |

## Licence and thanks

Gloss is under the MIT licence; see `LICENSE`.

- The window is drawn with [Rune](https://github.com/anomalyco/rune) (MIT).
- The voice is the Phonon 31m English model by Gradium (Apache 2.0, `assets/voice/LICENSE-APACHE.txt`), run by the `ptts` crate and played by `rodio`. The voice is synthetic; it is not a recording of a person.
