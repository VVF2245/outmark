<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/outmark-banner-dark@2x.png">
  <img alt="OutMark: PDF ↔ Markdown and more file tools" src="assets/outmark-banner-light@2x.png">
</picture>

<p align="center">
  <a href="https://github.com/VVF2245/outmark/actions/workflows/ci.yml"><img alt="CI status" src="https://github.com/VVF2245/outmark/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/license-AGPL--3.0-EA6A12"></a>
  <img alt="Platforms: Windows and macOS" src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS-1E293B">
</p>

<p align="center">
  <strong>Turn PDFs into clean Markdown, and Markdown into polished PDFs, without your files ever leaving your computer.</strong>
</p>

---

OutMark is a desktop app for people who work with notes, slides and documents. Drop in your files, choose a few options and get the result in your Downloads folder. There is no account, no upload, no network access and no telemetry.

## Download

Get the latest version from the [**Releases page**](https://github.com/VVF2245/outmark/releases/latest):

| System | File |
| --- | --- |
| **Windows** (64-bit), installer | `OutMark-<version>-windows-x64-setup.exe` |
| **Windows** (64-bit), portable | `OutMark-<version>-windows-x64.zip` |
| **macOS** (Apple Silicon and Intel) | `OutMark-<version>-macos-universal.zip` |

On Windows, the installer is the easiest choice (from version 0.3.0). It needs no administrator rights, adds OutMark to the Start menu and, if you want, to the desktop, and you uninstall it from the Windows settings like any other app. The portable zip and the macOS zip install nothing: unzip them and follow the guide inside, `LEEME.txt` in Spanish or, in versions after 0.1.0, also `README.txt` in English. The builds are not signed with a paid certificate, so your system shows a security warning the first time, and the guide explains how to continue.

Version 0.1.0 is in Spanish. Later versions are in Spanish and English: they start in your system language, and you can change it in the settings. You can also [build it from source](#development).

## Features

### PDF → Markdown

| You have | You get |
| --- | --- |
| **Notes, articles and books** | Headings, paragraphs, lists, bold and italic, code blocks and multi-column text in reading order |
| **Slide decks** | One section per slide, with its title and nested bullets |
| **Tables** | Markdown tables, with numeric columns aligned |
| **Tables of contents** | A nested list, with the page numbers of the PDF |
| **Images** | PNG files linked from the document; logos and tiny icons are filtered out, unless you ask for all of them |
| **Diagrams on slides** | A picture of the whole slide, so the drawing is not lost |

OutMark detects whether a PDF is a document or a slide deck, and you can always choose yourself. By default, text that repeats on many pages, such as headers, footers, page numbers or a stamp, is kept only the first time, and the report says how many lines were removed. You can choose to remove it only from the margins, or to keep everything. You can also convert only a range of pages.

### PDF → Word

In versions after 0.3.0. The same reading of the PDF, with the same options, as a single `.docx` to edit in Word, Google Docs or LibreOffice. Headings use Word's own styles, so the navigation pane and the automatic table of contents work, and lists, tables, bold and italic can be edited as usual. The images go inside the file.

It is a document to edit, not a visual copy: it does not keep the fonts, the columns or the exact position of things.

### Markdown → PDF

Choose the paper size, margins and font size, and get a PDF with the same typography on every computer. It supports headings, emphasis, nested and task lists, code blocks, tables, quotes, links and local images.

### Built for batches

- Convert many files at once in a single queue
- See the progress of each file and of the whole batch, and every warning and error, on one screen
- Cancel a file or a batch, and retry the ones that failed
- Copy a plain-text report of what happened
- Choose the destination folder, and jump to any result from the app
- Existing files are never overwritten

### Right-click menu (Windows)

OutMark can add an "OutMark" submenu to the right-click menu of your files. The first time you open the app, it asks whether you want them; you can add or remove them later in Settings, under "Right-click menu".

- **PDF files:** "Open in OutMark", "Convert to Markdown" and, in versions after 0.3.0, "Convert to Word".
- **Markdown files (`.md`, `.markdown`):** "Open in OutMark" and "Convert to PDF".
- **Convert** opens no window. The results are saved next to the original files, and a notification tells you when it is done. If a file has warnings or errors, OutMark opens on the Jobs screen with that batch.
- **Open** shows the tool with the files in its list and your saved options. You click Convert, and the results are saved next to the original files; "Save in the folder" sends one to your output folder instead. If OutMark is already open, it uses the same window.
- **Several files:** select them all and use the entry once. They go together as a single batch. Files of the wrong type are skipped, and you are told. Explorer may hide the submenu when more than 15 files are selected.
- **Windows 11:** the submenu is in "Show more options".
- **Installed version:** uninstalling OutMark removes the entries too. Installing a new version over the old one keeps them and adds the new ones.
- **Portable zip: remove them before you delete the OutMark folder.** Otherwise the entries stay in the menu, broken. Remove them in Settings. If you move the folder, open OutMark once and it fixes the path of the entries.
- **More than one copy:** the menu runs the copy you opened last. To go back to an older version, remove the menu first in the new one and add it again in the old one: the old one does not know the newer entries, and they would stay behind.

### Yours to set up

Pick a tool on the home screen. Your files and options stay there while you move around the app. The options are folded under Advanced settings, where you can save the current ones as your default (the page range is never saved) or go back to the usual values, which also forgets what you saved. The settings have the language (Spanish or English), the theme (light, dark or the system's) and the output folder.

### Honest about its limits

Reading structure from a PDF is heuristic, so OutMark tells you what it could not do instead of hiding it. Each conversion comes with a report: an unclear table, skipped images, or the mode it chose.

## Current limitations

- **No OCR:** scanned or handwritten PDFs have no text to extract.
- **Formatting:** bold and italic are not marked in headings, tables or tables of contents, nor in a document that is bold from start to end.
- **Formulas:** they come out as plain text, without their layout (fractions, superscripts and subscripts).
- **Tables:** merged cells, cells with several lines in the body of a table and tables that cross a page are not understood. A header whose cells take several lines is joined, and the report says so to let you check it. Tables on slides stay as text, with a warning.
- **Tables of contents:** only those with dot leaders are recognised, in documents (not in slides). A page footer that is kept splits the list in two.
- **Images:** they are placed after the text of their page, not at their exact position. Some figures embedded by LaTeX are not found.
- **Columns:** the result has no columns, so multi-column text becomes a single column in reading order. This is checked with LaTeX and official gazette PDFs, not with Word or InDesign files.
- **Unsigned builds:** Windows and macOS show a security warning the first time you open the app.

## How it works

```mermaid
flowchart LR
    PDF[PDF] -->|PDFium| IR[Document model]
    MD[Markdown] -->|pulldown-cmark| IR
    IR -->|Markdown writer| OUTMD[.md and images]
    IR -->|Typst| OUTPDF[.pdf]
    IR -->|Word writer| OUTDOCX[.docx]
```

Every format is read into, or written from, one neutral document model, so a new format needs one reader and one writer instead of a converter for every pair. A new tool is a module registered in the engine, and the interface draws itself from the tool's description.

Built with [Tauri 2](https://tauri.app/), [Rust](https://www.rust-lang.org/), [React](https://react.dev/) and TypeScript, [PDFium](https://pdfium.googlesource.com/pdfium/) to read PDFs and an embedded [Typst](https://typst.app/) to write them.

```text
crates/core      domain: document model, Tool contract, errors, jobs (depends on nothing)
crates/engines   adapters: Markdown reader and writer, PDF reader (PDFium), PDF writer (Typst), Word writer
crates/tools     use cases (md_to_pdf, pdf_to_md, pdf_to_docx) and the tool registry
src-tauri        desktop shell: Tauri commands, job queue, wiring
src              React interface, drawn from the tool descriptors (Spanish and English)
public           theme.js: applies the saved theme before the window is painted
fixtures         sample documents and golden files
licenses         third-party license texts shipped with the program
packaging        user guides shipped in the zips, and release notes
scripts          get-pdfium.ps1 (downloads PDFium with a pinned checksum) and release checks
```

Dependencies only point one way: `core ← engines ← tools ← src-tauri`.

## Development

You need [Rust](https://rustup.rs/) (stable), [Node.js](https://nodejs.org/) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your platform. The PDFium script needs PowerShell: Windows includes it, and on macOS you can install it with `brew install --cask powershell`.

```bash
git clone https://github.com/VVF2245/outmark.git
cd outmark
npm install
```

Download PDFium once (the script verifies a pinned SHA-256):

```powershell
# Windows
powershell -File scripts/get-pdfium.ps1

# macOS
pwsh scripts/get-pdfium.ps1 -Platform mac-univ
```

Run the app and the tests:

```bash
npm run tauri dev
cargo test --workspace
npm test
```

`cargo test` also regenerates the TypeScript types in `src/shared/ipc/bindings/`, which are committed. Without PDFium, the tests that need it are skipped locally and fail on CI; set `PDFIUM_DIR` to use a library from another folder.

<details>
<summary>Golden files and fixtures</summary>

Expected outputs are compared exactly. After an intended change, regenerate them and review the diff:

```bash
UPDATE_GOLDEN=1 cargo test --workspace            # bash / zsh
```

```powershell
$env:UPDATE_GOLDEN = "1"; cargo test --workspace  # PowerShell
Remove-Item Env:UPDATE_GOLDEN
```

The PDFs in `fixtures/pdf/` come from the `.typ` files next to them. Edit those and run:

```bash
cargo run -p outmark-engines --example gen_fixtures
```

</details>

<details>
<summary>Release builds</summary>

The program is a folder, not a single file, because PDFium ships next to the executable. [`ci.yml`](.github/workflows/ci.yml) has the exact steps:

```bash
# Windows: builds the installer in target/release/bundle/nsis and target/release/OutMark.exe.
#   The installer takes PDFium and the licenses from the CI config (THIRD-PARTY-LICENSES.html
#   must exist). The portable zip is the exe in a folder together with
#   pdfium/win-x64/bin/pdfium.dll, LICENSE, NOTICE, licenses/ and pdfium/win-x64/LICENSE
npx tauri build --bundles nsis --config src-tauri/ci/windows-installer.conf.json

# macOS: the library goes inside the .app, so Tauri signs it with the rest.
#   Universal build; needs the aarch64-apple-darwin and x86_64-apple-darwin Rust targets
npx tauri build --bundles app --config src-tauri/ci/macos-pdfium.conf.json --target universal-apple-darwin
```

A tag `vX.Y.Z` builds both systems and creates a draft GitHub release, which is published by hand.

</details>

## Contributing

Issues and pull requests are welcome. Contributions are accepted under the same license as the project.

## License

Copyright (C) 2026 Luis Hernández Cuadrado. Licensed under the [GNU AGPL-3.0](LICENSE).

Third-party components keep their own licenses: see [NOTICE](NOTICE) and the [licenses](licenses) folder.
