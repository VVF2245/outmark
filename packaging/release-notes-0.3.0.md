A Windows installer, bold and italic from your PDFs, and headings that look the way they do in a Markdown viewer. As before, your files never leave your computer: no account, no upload, no telemetry.

## Download

| System | File |
| --- | --- |
| **Windows** (64-bit), installer | `OutMark-0.3.0-windows-x64-setup.exe` |
| **Windows** (64-bit), portable | `OutMark-0.3.0-windows-x64.zip` |
| **macOS** (Apple Silicon and Intel) | `OutMark-0.3.0-macos-universal.zip` |

On Windows, the installer is the easiest choice. The two zips install nothing: unzip them and follow the guide inside, **`LEEME.txt`** in Spanish or **`README.txt`** in English.

The builds are not signed with a paid certificate, so Windows and macOS show a security warning the first time you open them. With the installer, click **More info** and then **Run anyway**; for the zips, the guide inside explains how to continue. `SHA256SUMS.txt` lets you verify the downloads.

**Coming from an older version?**

- **To keep using a zip:** delete the old folder and unzip the new one in its place.
- **To move to the installer on Windows:** if you added the right-click menu, remove it first in the Settings of the old version. Then delete the old folder, install OutMark and add the menu again in Settings.

## What's new

- **Windows installer.** It needs no administrator rights and adds OutMark to the Start menu and, if you want, to the desktop. You uninstall it from the Windows settings like any other app, and that removes the right-click menu too.
- **Bold and italic** are kept when converting a PDF to Markdown, in paragraphs and lists.
- **Headings in Markdown → PDF** have the sizes of a Markdown viewer, with a thin line under the first two levels, so each level is easy to tell apart.
- **"Open in OutMark" saves next to the original.** Files opened from the right-click menu are no longer saved in Downloads. The list marks them, and a "Save in the folder" link sends one to your chosen folder instead. Files you add from the window still go to that folder.

## Fixed

- Letters in formulas were lost when converting a PDF to Markdown.
- Paragraphs on very short pages were joined into one.

## Known limitations

- No OCR: scanned or handwritten PDFs have no text to extract
- Bold and italic are not marked in headings, tables or tables of contents, nor in a document that is bold from start to end
- Formulas come out as plain text, without their layout (fractions, superscripts and subscripts)
- Merged cells, multi-line cells in the body and tables across pages are not understood; tables on slides stay as text, with a warning
- Only tables of contents with dot leaders are recognised; a page footer that is kept splits the list in two
- Images are placed after the text of their page, not at their exact position, and some LaTeX figures are not found
- Multi-column text becomes a single column, because Markdown has no columns
- The right-click menu is Windows only. With the portable zip, remove it in the settings before you delete the OutMark folder.

## License

GNU AGPL-3.0. The full list of third-party licenses is in `THIRD-PARTY-LICENSES.html`, inside each download.
