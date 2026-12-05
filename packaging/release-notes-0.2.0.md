A new interface in Spanish and English, a right-click menu on Windows, and cleaner Markdown from real-world PDFs. As before, your files never leave your computer: no account, no upload, no telemetry.

## Download

| System | File |
| --- | --- |
| **Windows** (64-bit) | `OutMark-0.2.0-windows-x64.zip` |
| **macOS** (Apple Silicon and Intel) | `OutMark-0.2.0-macos-universal.zip` |

Unzip it and follow the guide inside: **`LEEME.txt`** in Spanish or **`README.txt`** in English. There is nothing to install.

The builds are not signed with a paid certificate, so Windows and macOS show a security warning the first time you open the app. The guide explains how to continue. `SHA256SUMS.txt` lets you verify the downloads.

**Coming from 0.1.0?** Delete the old folder and unzip the new one in its place.

## What's new

- **Spanish and English.** The app starts in your system language, and you can change it in the settings, together with the theme (light, dark or the system's).
- **A new interface.** Pick a tool on the home screen. The options are folded under Advanced settings, where you can save your own default or go back to the usual values. Each conversion shows its progress and full report on the Jobs screen.
- **Right-click menu on Windows.** An "OutMark" submenu on PDF and Markdown files, to convert without opening a window or to open them in the app. It is optional: OutMark asks the first time, and you can add or remove it in the settings.
- **Repeated text.** Headers, footers, page numbers and stamps repeated on many pages are now kept only the first time by default. You can also remove them only from the margins, or keep everything.
- **Tables of contents** become a nested list, with the page numbers of the PDF.
- **Table headers** whose cells take several lines are joined into one row, and the report says so.
- **Images:** a new option keeps every image, small icons and repeated logos included.
- **A clearer report.** The same warning on several pages is one line that lists the pages.

## Known limitations

- No OCR: scanned or handwritten PDFs have no text to extract
- Bold and italic are not kept when reading a PDF
- Merged cells, multi-line cells in the body and tables across pages are not understood; tables on slides stay as text, with a warning
- Only tables of contents with dot leaders are recognised; a page footer that is kept splits the list in two
- Images are placed after the text of their page, not at their exact position, and some LaTeX figures are not found
- Multi-column text becomes a single column, because Markdown has no columns
- The right-click menu is Windows only. Remove it in the settings before you delete the OutMark folder.

## License

GNU AGPL-3.0. The full list of third-party licenses is in `THIRD-PARTY-LICENSES.html`, inside each download.
