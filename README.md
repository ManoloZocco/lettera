<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/hero-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/hero-light.webp" alt="Lettera. Write books, theses and articles. Without paying for three apps. A free Markdown editor for macOS, Windows and Linux. The Lettera window: a letter writes itself on a blank page, “Dear writer, there is only the page here. Everything else waits at the edges.”">
</picture>

**Lettera is a Markdown editor for macOS, Windows and Linux** that puts in one app the focus modes of iA Writer, the chapter compile of Scrivener and a thesaurus that gives you synonyms already in the form your sentence needs. With the paid apps in [the comparison](https://manolozocco.github.io/lettera/#confronto) (in Italian), on a Mac, you would spend more than €260 in the first year; Lettera is free and will stay free, under the GPL 3 and with no account, and your writing stays in Markdown files on your computer.

> **[Download Lettera](#install)** · [Try it in your browser](https://manolozocco.github.io/lettera/prova/?lang=en) · [All releases](https://github.com/ManoloZocco/lettera/releases)

**English** · [Italiano](README.it.md)

- **Synonyms in the right form.** Ask for a synonym of “crawled” and you get “crept”, already in the past tense, instead of a list of base forms to adapt; in Italian, “cantavamo” (we used to sing) becomes “canticchiavamo”. The thesaurus handles tense, person, gender and number in Italian and in English, and works offline. I haven't found another editor that does this.
- **A book out of a folder of chapters.** As in Scrivener, you choose which chapters go in and in what order, and Compile joins them into one Word, OpenDocument or PDF file, with the footnotes numbered straight through. Scrivener costs €69.99 for each system and has no Linux version.
- **Word files that need no fixing.** Lettera writes `.docx` and `.odt` files by itself, with nothing else to install: real footnotes, images with captions, table headers repeated on every page.
- **Focus on the sentence, or only on the dialogue.** Sentence, paragraph or line focus, typewriter scrolling and a distraction-free mode, as in iA Writer. Dialogue focus lights only the lines people speak, so you can reread a scene like a script.
- **Formulas pasted from ChatGPT come out typeset**, even when they have lost their dollar signs, and a few lines of Mermaid turn into a diagram.
- **Plain Markdown files in your own folders.** On the page you see headings and bold instead of the symbols; on disk every document stays a `.md` file that any program can open. In the vault, the folder you choose for your writing, each document also keeps a month of versions to compare and restore.
- **Small, and quick to open.** 18 MB to download on a Mac, 16 MB on Windows, and ready to type in 0.85 seconds on a MacBook Air M1, sooner than Apple Notes.[^launch] No account, no usage statistics.

[^launch]: Measured on 29 November 2026 on a MacBook Air M1 with 8 GB of memory and macOS 27.2, with Lettera 0.2.68: the time from launching the app to the moment its window stops changing. Median of five consecutive launches, and of three after clearing the cache with `sudo purge`. Lettera started on a blank page, Notes on the last open note.

---

## Synonyms that fit the sentence

Select a word and open the thesaurus: it works back to the base form, from “crawled” to “crawl”, finds the synonyms, grouped by meaning, and gives each one back in the form of the word you selected. The replacement keeps capitals and bold, and a single undo brings back the word you had.

The dictionaries are inside the app: about 27,700 Italian entries from Wiktionary, with the inflected forms of Morph-it!, and 98,700 English ones from Open English WordNet.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/thesaurus-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/thesaurus-light.webp" alt="The sentence “As children we crawled under the table to hide.”: the word “crawled” is selected, the thesaurus opens with synonyms already in the past tense, and “crept” takes its place.">
</picture>

---

## From a folder of chapters to a manuscript

A **project** is a folder of chapters. Put them in order, choose which ones go in and what separates them, and **Compile** joins them into one manuscript, as in Scrivener: **Word**, **OpenDocument** or **PDF**, with the footnotes numbered straight through. Typeface, margins and page numbers apply to the manuscript only, and the chapters stay as they are.

A single document exports to **Word** or **OpenDocument** too, in a Classic or Modern style, or you can print it or save it as **PDF** exactly as it looks in the editor, formulas and diagrams included.

If you write in the **vault**, every chapter keeps its own **history**: the versions of the last month, to compare with the text as it is now and to restore without losing what was there.

If the power goes out while you save, the chapter **stays as it was**, because Lettera writes the new version to a file next to it and then swaps it in at once. And when Dropbox, iCloud, Git or another program changes a file you have open, Lettera reloads it; if you had changes of your own, it asks which version to keep.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/history-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/history-light.webp" alt="The chapters of the project “The Seven O'Clock Tram” in the sidebar, the Compile window with the preview of the manuscript, then the history of the chapter “The Stop” with an earlier version open, removed lines in red and added lines in green.">
</picture>

---

## Only what you are writing stays lit

- **Focus** keeps your current sentence lit, or the paragraph, or the line if you write verse, and lets the rest fade as much as you like.
- **Dialogue focus** lights only the spoken lines and leaves the speech tags dim. It recognizes the quotation marks and dashes of six languages.
- **Typewriter** keeps the line still on the screen, like the platen of a real typewriter.
- **Distraction-free** hides the bars and menus until you move the mouse to the edge.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/focus-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/focus-light.webp" alt="A page about Focus: first only the sentence “This is the sentence I'm on” stays lit, then its whole paragraph, Typewriter keeps the line in the middle of the screen, and Distraction-free hides the bars.">
</picture>

---

## Formulas and diagrams as you type them

- Type the **LaTeX** and the formula draws itself.
- Type the lines of a **Mermaid** diagram and the diagram appears.
- Paste an answer from **ChatGPT** or **NotebookLM** and its formulas are typeset, while a price like “5$” stays text.

The file keeps the LaTeX and the Mermaid code, readable in any editor. There are **tables**, **footnotes** and eight kinds of **callout** too.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/formulas-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/formulas-light.webp" alt="A formula typed in LaTeX, t = d over v, sets itself on Enter; then a few lines of Mermaid draw a diagram: Idea, Outline, Draft, Revision.">
</picture>

---

## One page, split in two

The **same chapter** from the beginning on the left and from the end on the right, or **two different documents** side by side, each with its own tabs: the outline next to the chapter, the notes next to the draft.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/split-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/split-light.webp" alt="A page about split view splits in two: the beginning on the left, the end on the right, where a new sentence is typed.">
</picture>

---

## Recorded keyboards and ambient sounds

Recordings of two real mechanical keyboards, **Cherry MX Brown** and **Cherry MX Black**, with a sound for every key as it goes down and as it comes back up. And **seven channels to mix**: rain, thunderstorm, fireplace, stream, waves, café and noise. Save a mix as “Rainy night” and it will be there tomorrow. Each recording downloads the first time you switch it on, and from then on plays offline.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/ambient-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/ambient-light.webp" alt="The ambient sound mixer opens from the status bar next to a page about sounds: rain, fireplace and café are switched on with their volumes, and the mix is saved as “Rainy night”.">
</picture>

---

## A little every day

A **word goal** for the day, with a bar that fills up as you write, your **writing streak** and a map of the last month in the sidebar, and a **Pomodoro timer** in the status bar.

At the bottom you see the words, the **characters including spaces** (the count publishers and writing contests ask for) and the reading time. Select a passage and only that is counted.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/goals-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/en/goals-light.webp" alt="A page about daily goals, with the statistics in the sidebar: today's words and the streak. The Pomodoro timer starts from the status bar, then a new sentence takes the day past its goal of 500 words and the bar turns green.">
</picture>

---

## Any text file, with a double click

A Python or Rust script, a `.txt`, a log, a `.csv`, a `.json`, an `.env`: Lettera opens them all, each in the right place.

- **Markdown** opens in the editor, with headings and bold already on the page.
- **Text and code** open in the code view exactly as they are on disk, with line numbers, syntax highlighting for nineteen languages, find and replace with regular expressions, and multiple cursors. Line endings and encoding stay as they were, even when the file comes from Windows, and when you save, the file changes only where you touched it.
- **`.rtf`, `.docx` and `.odt`** become a new Markdown tab, with their formatting and images. The original file is never overwritten.

<details>
<summary><strong>Making Lettera the default app for a type of file</strong></summary>

- **macOS:** select the file, choose **File › Get Info**, pick Lettera under **Open with**, click <kbd>Change All…</kbd> and confirm.
- **Windows:** right-click the file, choose **Open with › Choose another app**, select Lettera and choose to always use it.
- **Linux**, with the `.deb` or the `.rpm`: right-click the file, choose **Open With…**, pick Lettera and make it the default for that type. The AppImage doesn't install itself in the system, so the file manager doesn't know about it.

</details>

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

---

## Themes, typefaces and the keyboard

Nine themes, including Sepia, Nord and two high-contrast ones, and the dark one can switch on by itself between two times you choose; four typefaces included, from the bookish Literata to the typewritten Special Elite, or any typeface on your computer; a column of 55, 65 or 80 characters and a first-line indent, as in novels. Every command is in the **command palette**, a click changes any shortcut, and the file tree, tabs and panels work from the keyboard alone and with a **screen reader**.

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
curl -fsSL https://github.com/ManoloZocco/lettera/releases/latest/download/install-macos-aarch64.sh | bash
```

For a specific version, pre-releases included, download the script and pass it the tag:

```bash
curl -fsSL -o install.sh https://github.com/ManoloZocco/lettera/releases/latest/download/install-macos-aarch64.sh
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
git clone https://github.com/ManoloZocco/lettera.git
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

Lettera is free software: you can redistribute it and modify it under the terms of the **GNU General Public License** as published by the Free Software Foundation, either version 3 or (at your option) any later version. It comes without any warranty. The full text is in [LICENSE](LICENSE). The document engine in `crates/lettera-model` and `crates/lettera-formats` is also yours to reuse under MIT or Apache 2.0, at your option.

Lettera stands on other people's work, and I'm grateful for it. The data and assets the app includes or downloads keep their own licenses:

- **Thesaurus:** Italian synonyms from the Italian Wiktionary (CC BY-SA 4.0) and from LibreOffice's Italian thesaurus, maintained by LibreItalia (GPL 3); inflected forms from Morph-it! by Marco Baroni and Eros Zanchetta (CC BY-SA 2.0); English synonyms from Open English WordNet (CC BY 4.0), based on Princeton WordNet; word order from Robyn Speer's wordfreq frequencies. Details in [NOTICE.md](src-tauri/resources/thesaurus/NOTICE.md).
- **Keyboard sounds:** the [Mechvibes](https://github.com/hainguyents13/mechvibes) packs distributed through [thock-soundpacks](https://github.com/kamillobinski/thock-soundpacks) (MIT), credited in `public/sounds/*/CREDITS.md`.
- **Ambient sounds:** recordings from [Freesound](https://freesound.org) in the public domain (CC0), with their authors listed in [scripts/ambient/CREDITS.md](scripts/ambient/CREDITS.md).
- **Typefaces:** Literata, Inter and JetBrains Mono (SIL Open Font License 1.1) and Special Elite (Apache 2.0), with their licenses next to the files in `public/fonts/`.
- **Code:** [Tauri](https://tauri.app), [React](https://react.dev), [TipTap](https://tiptap.dev) and [ProseMirror](https://prosemirror.net), [CodeMirror](https://codemirror.net), [KaTeX](https://katex.org), [Mermaid](https://mermaid.js.org) and the other libraries listed in `package.json` and the `Cargo.toml` files.
