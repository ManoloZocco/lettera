<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/hero-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/hero-light.webp" alt="Lettera. A text editor for people who write. Nothing in the way. Leave only what matters on the page: your text. The Lettera window: a letter writes itself on a blank page, “Dear writer, there is only the page here. Everything else waits at the edges.”">
</picture>

## A fast, free and open Markdown editor for macOS, Windows and Linux.

Its tools turn up when you look for them, and what you write stays in plain Markdown files on your own computer. It is free and will stay free, with **no account** and **no subscription**, and its code is right here, under the **GPL 3**.

> **[Download Lettera](#install)** · [Try it in your browser](https://manolozocco.github.io/lettera/prova/?lang=en) · [All releases](https://github.com/ManoloZocco/lettera/releases)

**English** · [Italiano](README.it.md)

---

## Why Lettera

- **It opens faster than Apple Notes.** On a MacBook Air M1 it is ready to type in 0.85 seconds, while Notes takes 1.2; from a cold start with the cache cleared, 1.6 seconds against 2.1.[^launch] In Settings you can have it start straight on a blank page.
- Your texts stay **Markdown files on your own disk**, in your own folders, and any other program can open them. Lettera collects **no usage statistics** and goes online only to check for updates and to download the sounds you switch on.
- It opens **any text file**, from a Python or Rust script to a `.txt`, an `.env` or an `.rtf`, and leaves code as it is, with the same line endings and the same encoding even when the file comes from Windows. Make it the default app once and [a double click is enough](#any-text-file-with-a-double-click).
- What other apps sell separately is already inside: focus modes, projects compiled into a manuscript, a thesaurus, ambient sounds, daily goals. On a Mac, the apps that do the same things cost **more than €260** in the first year ([the comparison, with prices](https://manolozocco.github.io/lettera/#confronto), in Italian).

[^launch]: Measured on 29 November 2026 on a MacBook Air M1 with 8 GB of memory and macOS 27.2, with Lettera 0.2.68: the time from launching the app to the moment its window stops changing. Median of five consecutive launches, and of three after clearing the cache with `sudo purge`. Lettera started on a blank page, Notes on the last open note.

---

## Write, and the formatting follows

- Two hashes and a space make a **heading**.
- Two asterisks around a word make it **bold**.
- Select a word and a bar appears below it: **highlight**, **italic**, **underline**, even one inside the other.
- When a passage deserves a box of its own, there are **eight kinds of callout**, from note to warning.

Underneath, each document is a **Markdown file in your own folders**. Obsidian opens it today, and so will any editor twenty years from now.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/format-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/format-light.webp" alt="Lettera writing a page that explains itself: two hashes turn into a heading, two asterisks into bold, two hyphens into a dash; the words “these words” get highlight and italic from the formatting bar, a note becomes a green callout from the command palette and a line becomes a quote.">
</picture>

---

## Only what you are writing stays lit

- **Focus** keeps your current sentence lit, or the paragraph, or the line if you write verse, and lets the rest fade.
- **Typewriter** keeps the line still in the middle of the screen, like the platen of a real typewriter.
- **Distraction-free** hides the bars and menus until you move the mouse to the edge, and **Dialogue focus** lights up only the lines people speak.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/focus-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/focus-light.webp" alt="A page about Focus: first only the sentence “This is the sentence I'm on” stays lit, then its whole paragraph, Typewriter keeps the line in the middle of the screen, and Distraction-free hides the bars.">
</picture>

---

## Words in the right form

The thesaurus works back to the base form of a word and offers synonyms in the form your sentence needs.

For **“crawled”** it finds **“crawl”** and suggests **“crept”**, already in the past tense; in Italian, **“cantavamo”** (we used to sing) becomes **“canticchiavamo”**.

It knows **tense, person, gender and number** in Italian and in English, and it **works offline**.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/thesaurus-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/thesaurus-light.webp" alt="The sentence “As children we crawled under the table to hide.”: the word “crawled” is selected, the thesaurus opens with synonyms already in the past tense, and “crept” takes its place.">
</picture>

---

## One page, split in two

The **same chapter** from the beginning on the left and from the end on the right, or **two different documents** side by side, each with its own tabs: the outline next to the chapter, the notes next to the draft.

The book's folder sits in the sidebar.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/split-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/split-light.webp" alt="A page about split view splits in two: the beginning on the left, the end on the right, where a new sentence is typed.">
</picture>

---

## From draft to book

A **project** is a folder of chapters. Put them in order, choose which ones go in, and **Compile** joins them into one manuscript, as **Word**, **OpenDocument** or **PDF**, with page numbers and the layout you pick.

A single document exports to **Word** or **OpenDocument** too, with real footnotes and image captions, or you can print it or save it as **PDF** exactly as it looks in the editor, formulas and diagrams included.

If you write in the **vault** (the folder you choose for your writing), every chapter keeps its own **history**: the versions of the last month, to compare with the text as it is now and to restore without losing what was there.

If the power goes out while you save, the chapter **stays as it was**, because Lettera writes the new version to a file next to it and then swaps it in at once. And when Dropbox, iCloud, Git or another program changes a file you have open, Lettera reloads it; if you had changes of your own, it asks which version to keep.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/history-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/history-light.webp" alt="The chapters of the project “The Seven O'Clock Tram” in the sidebar, the Compile window with the preview of the manuscript, then the history of the chapter “The Stop” with an earlier version open, removed lines in red and added lines in green.">
</picture>

---

## Formulas and diagrams as you type them

- Type the **LaTeX** and the formula draws itself.
- Type the lines of a **Mermaid** diagram and the diagram appears.
- A formula copied from **ChatGPT** or **NotebookLM** renders as soon as you paste it.

The file keeps the LaTeX and the Mermaid code, readable in any editor, and there are **tables** and **footnotes** too.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/formulas-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/formulas-light.webp" alt="A formula typed in LaTeX, t = d over v, sets itself on Enter; then a few lines of Mermaid draw a diagram: Idea, Outline, Draft, Revision.">
</picture>

---

## Real sounds, and a place to write in

Recordings of two real mechanical keyboards, **Cherry MX Brown** and **Cherry MX Black**, with a sound for every key: the strike as it goes down and the click as it comes back up.

And **seven channels to mix**: rain, thunderstorm, fireplace, stream, waves, café and white, pink or brown noise. Save a mix as **“Rainy night”** and it will be there tomorrow.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/ambient-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/ambient-light.webp" alt="The ambient sound mixer opens from the status bar next to a page about sounds: rain, fireplace and café are switched on with their volumes, and the mix is saved as “Rainy night”.">
</picture>

---

## A little every day

You set a **word goal** for the day and a bar fills up as you write; the sidebar keeps your **writing streak** and a map of the last month.

The **Pomodoro timer** sits in the status bar, with twenty-five minutes of writing and five of rest.

At the bottom, as you write, you see the words, the **characters including spaces** (the count publishers and writing contests ask for) and the reading time. Select a passage and only that is counted.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/goals-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/goals-light.webp" alt="A page about daily goals, with the statistics in the sidebar: today's words and the streak. The Pomodoro timer starts from the status bar, then a new sentence takes the day past its goal of 500 words and the bar turns green.">
</picture>

---

## The page the way you like it

- **Nine themes**, including Sepia, Nord, Dracula and two high-contrast ones, or **Auto**, which follows the system; the dark theme can also switch on by itself between two times you choose.
- **Four typefaces** included, from Literata, a serif made for books, to Special Elite, which looks typewritten, or any typeface on your computer.
- The page to your measure: a column of 55, 65 or 80 characters, line spacing, space between paragraphs and a first-line indent, as in novels.

Type the name of any command in the **command palette** and it's there; the **shortcuts** panel shows them all, and a click changes one. The file tree, tabs and panels work from the keyboard alone, and with a **screen reader** every panel has a name and every button says its shortcut.

---

## Any text file, with a double click

A Python or Rust script, a `.txt`, a log, a `.csv`, a `.json`, an `.env`: Lettera opens them all, each in the right place.

- **Markdown** opens in the editor, with headings and bold already on the page.
- **Text and code** open in the code view exactly as they are on disk, with line numbers, syntax highlighting for nineteen languages, find and replace with regular expressions, and multiple cursors. When you save, the file changes only where you touched it.
- **`.rtf`, `.docx` and `.odt`** become a new Markdown tab, with their formatting and images. The original file is never overwritten: you save the text as Markdown or export it again to Word or OpenDocument.

For a double click to open Lettera, choose it once for each type of file:

- **macOS:** select the file, choose **File › Get Info**, pick Lettera under **Open with**, click <kbd>Change All…</kbd> and confirm.
- **Windows:** right-click the file, choose **Open with › Choose another app**, select Lettera and choose to always use it.
- **Linux**, with the `.deb` or the `.rpm`: right-click the file, choose **Open With…**, pick Lettera and make it the default for that type. The AppImage doesn't install itself in the system, so the file manager doesn't know about it.

<details>
<summary><strong>Every extension Lettera recognizes</strong></summary>

- **Markdown:** `.md` `.markdown` `.mdx` `.mdown` `.mkd`
- **Text and data:** `.txt` `.text` `.log` `.csv` `.tsv` `.json` `.jsonc` `.yaml` `.yml` `.toml` `.xml` `.svg` `.plist`
- **Configuration:** `.ini` `.conf` `.cfg` `.env` `.properties`
- **Scripts:** `.sh` `.bash` `.zsh` `.fish` `.bat` `.cmd` `.ps1`
- **Code:** `.py` `.rs` `.go` `.c` `.h` `.cpp` `.cc` `.cxx` `.hpp` `.hh` `.java` `.kt` `.swift` `.js` `.mjs` `.cjs` `.jsx` `.ts` `.tsx` `.php` `.rb` `.lua` `.r` `.pl` `.sql`
- **Web:** `.html` `.htm` `.css` `.scss` `.less`
- **Documents to convert:** `.rtf` `.docx` `.odt`

</details>

> The [Lettera page](https://manolozocco.github.io/lettera/#funzioni) lists every feature, grouped by topic, next to a live window to try (the page is in Italian for now).

---

## Install

| System | You need | File to download |
| --- | --- | --- |
| **macOS** | 13.3 Ventura or later, Apple silicon or Intel | `_aarch64.dmg` for Apple silicon, `_x64.dmg` for Intel |
| **Windows** | 10 (version 1803 or later) or 11, 64-bit | `_x64-setup.exe` |
| **Linux** | 64-bit: Ubuntu 24.04, Debian 13, Fedora 40 or later | `.AppImage`, `.deb` or `.rpm` |

The files are in the [latest release](https://github.com/ManoloZocco/lettera/releases/latest).

> [!NOTE]
> Lettera doesn't come from an app store and isn't signed with Apple's or Microsoft's paid certificate, so the first time you open it, macOS and Windows ask for an extra confirmation:
>
> - **macOS 15 and later:** open Lettera from Applications and, at “Lettera Not Opened”, click <kbd>Done</kbd>. Then in **System Settings › Privacy & Security** click <kbd>Open Anyway</kbd>, and when macOS asks again click <kbd>Open Anyway</kbd> once more (not the blue <kbd>Move to Trash</kbd> button), confirming with Touch ID or your password.
>   - On **macOS 14 and earlier**, right-click Lettera, choose <kbd>Open</kbd> and confirm.
> - **Windows:** if the browser says the file isn't commonly downloaded, choose to keep it. At the blue “Windows protected your PC” window, click <kbd>More info</kbd>, then <kbd>Run anyway</kbd>.

From then on Lettera updates itself.

<details>
<summary><strong>macOS from the Terminal</strong></summary>

Despite its name, the script works on Intel Macs too: it downloads the right `.dmg` for your Mac, copies Lettera to Applications, removes the quarantine flag and opens it, so macOS shows no warning. It installs nothing else and doesn't change your Mac's security settings.

```bash
curl -fsSL [https://github.com/ManoloZocco/lettera/releases/latest/download/install-macos-aarch64.sh](https://github.com/ManoloZocco/lettera/releases/latest/download/install-macos-aarch64.sh) | bash
```

For a specific version, pre-releases included, download the script and pass it the tag:

```bash
curl -fsSL -o install.sh [https://github.com/ManoloZocco/lettera/releases/latest/download/install-macos-aarch64.sh](https://github.com/ManoloZocco/lettera/releases/latest/download/install-macos-aarch64.sh)
bash install.sh --tag v0.2.67
rm install.sh
```

On an administrator account the script doesn't ask for a password; on a standard account it installs Lettera in your own Applications folder (`~/Applications`).

</details>

<details>
<summary><strong>Linux from the terminal</strong></summary>

```bash
cd "$(xdg-user-dir DOWNLOAD)"

# AppImage: a single file, nothing to install
chmod +x Lettera_*_amd64.AppImage
./Lettera_*_amd64.AppImage

# .deb, for Debian, Ubuntu and derivatives
sudo apt install ./Lettera_*_amd64.deb

# .rpm, for Fedora and derivatives (on openSUSE: sudo zypper install)
sudo dnf install ./Lettera-*.x86_64.rpm
```

With `.deb` and `.rpm`, updates ask for your password.

</details>

---

## Build from source

You need [Bun](https://bun.sh), stable [Rust](https://rustup.rs) and the system dependencies of Tauri 2 ([list for each system](https://v2.tauri.app/start/prerequisites/)). On **Ubuntu and Debian**, the same list the release workflow uses:

```bash
sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libssl-dev patchelf file build-essential
```

Then:

```bash
git clone [https://github.com/ManoloZocco/lettera.git](https://github.com/ManoloZocco/lettera.git)
cd lettera
bun install
bun tauri dev        # run the app in development mode
bun run test         # frontend tests
cargo test --manifest-path src-tauri/Cargo.toml   # Rust backend tests
```

To build the installers without the key that signs the official updates:

```bash
bun tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

The files end up in `target/release/bundle/`. A copy built this way still looks for official updates and, when a new version comes out, replaces itself with the official release.

The official releases are built by GitHub Actions on every push to `main`: see [docs/RELEASING.md](docs/RELEASING.md).

---

## Report a problem

Open an [issue](https://github.com/ManoloZocco/lettera/issues) with the version (**Settings › About**), your operating system and the steps to reproduce it.

> [!IMPORTANT]
> Security vulnerabilities should be reported privately instead: see [SECURITY.md](SECURITY.md).

---

## License and thanks

Copyright © 2026 Manolo Zocco.

Lettera is free software: you can redistribute it and modify it under the terms of the **GNU General Public License** as published by the Free Software Foundation, either version 3 or (at your option) any later version. It comes without any warranty. The full text is in [LICENSE](LICENSE).

Lettera stands on other people's work, and I'm grateful for it. The data and assets the app includes or downloads keep their own licenses:

- **Thesaurus:** Italian synonyms from the Italian Wiktionary (CC BY-SA 4.0) and from LibreOffice's Italian thesaurus, maintained by LibreItalia (GPL 3); inflected forms from Morph-it! by Marco Baroni and Eros Zanchetta (CC BY-SA 2.0); English synonyms from Open English WordNet (CC BY 4.0), based on Princeton WordNet; word order from Robyn Speer's wordfreq frequencies. Details in [NOTICE.md](src-tauri/resources/thesaurus/NOTICE.md).
- **Keyboard sounds:** the [Mechvibes](https://github.com/hainguyents13/mechvibes) packs distributed through [thock-soundpacks](https://github.com/kamillobinski/thock-soundpacks) (MIT), credited in `public/sounds/*/CREDITS.md`.
- **Ambient sounds:** recordings from [Freesound](https://freesound.org) in the public domain (CC0), with their authors listed in [scripts/ambient/CREDITS.md](scripts/ambient/CREDITS.md).
- **Typefaces:** Literata, Inter and JetBrains Mono (SIL Open Font License 1.1) and Special Elite (Apache 2.0), with their licenses next to the files in `public/fonts/`.
- **Code:** [Tauri](https://tauri.app), [React](https://react.dev), [TipTap](https://tiptap.dev) and [ProseMirror](https://prosemirror.net), [CodeMirror](https://codemirror.net), [KaTeX](https://katex.org), [Mermaid](https://mermaid.js.org) and the other libraries listed in `package.json` and the `Cargo.toml` files.
