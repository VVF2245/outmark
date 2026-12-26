OutMark for Windows
===================

OutMark converts PDF to Markdown or Word, and Markdown to PDF, on your
computer.
It needs no internet and no account, and your documents never leave your
computer.

This is the portable version: it is not installed. If you prefer to install
it, with shortcuts in the Start menu and on the desktop, download the
installer "OutMark-...-setup.exe" from the project page.


HOW TO OPEN IT
--------------

1. If you are still looking at the contents of the .zip file, get out of
   there: right-click the .zip file and choose "Extract All...".
   If you open it without extracting it, the program will not work.

2. Go into the extracted folder and double-click "OutMark".

3. The first time, Windows may show the warning
   "Windows protected your PC". It appears because OutMark has no paid
   signature, not because a virus was found. To continue:
     - Click "More info".
     - Click "Run anyway".
   Do this only if the program came from someone you trust or from the
   official project page (the address is at the end of this text).


IMPORTANT
---------

- Do not take "OutMark" out of its folder and do not delete "pdfium.dll":
  it needs it to read PDF files. You can move the whole folder anywhere
  you like.

- To have it on your desktop: right-click "OutMark",
  "Show more options", "Send to" and "Desktop (create shortcut)".


HOW TO USE IT
-------------

1. On the home screen, choose what you want to do: "Markdown → PDF",
   "PDF → Markdown" or "PDF → Word".
2. Drag your files into the window or click "Browse files…".
3. If you want, change the options. Each one explains what it is for.
4. Click "Convert". The button shows how many files you are about to
   convert, for example "Convert 3 files".
5. When it finishes, the tool only shows a summary. Click "See jobs"
   (or "Jobs", at the top). There you will find each file with its
   "Show in folder" button to see the result. Warnings and errors are
   shown below each file.

The results are saved in your Downloads folder. You can choose another one
with "Change…", at the bottom of each tool, or in Settings (the gear at
the top right). OutMark never deletes or changes the original file, and
never overwrites a file that already exists.

OutMark starts in your system language: Spanish if your system is in
Spanish, otherwise English. You can change it in Settings, with the
buttons "System", "Español" and "English". You can also change the theme
there.


IF SOMETHING GOES WRONG
-----------------------

- "The document has no text that can be extracted": it is a scanned PDF
  or a photo. OutMark cannot yet read text inside images.

- The result is not perfect: a PDF does not store its structure well, so
  the conversion is approximate. The warnings of each file are shown
  below it, on the "Jobs" screen.

- The Word file does not look like the PDF: it is a document to edit, with
  its headings, lists, tables and images, not an exact copy. It does not
  keep the columns or the fonts. It opens with Word, Google Docs or
  LibreOffice.

- The window is blank or the program does not open: install
  "Microsoft Edge WebView2 Runtime", free, from the Microsoft page:
  https://developer.microsoft.com/microsoft-edge/webview2/
  Windows 11 already includes it.


RIGHT-CLICK MENU
----------------

The first time you open OutMark, it asks whether you want to add an
"OutMark" submenu to the right-click menu. If you say no, you can add it
later in Settings, under "Right-click menu".

- On PDF files: "Open in OutMark", "Convert to Markdown" and "Convert to
  Word". "Open" uses the "PDF → Markdown" tool.
- On .md and .markdown files: "Open in OutMark" and "Convert to PDF".
- In Windows 11 it is under "Show more options".
- "Convert" opens no window: it saves the result next to the original and
  tells you with a notification. If a file has warnings or errors,
  OutMark opens on the "Jobs" screen.
- "Open in OutMark" opens the tool with the files in its list. You click
  "Convert" and the result is saved next to the original. If you prefer
  your usual folder, click "Save in the folder" on that file.
- You can select several files at once: they are converted together, as
  a single batch. Explorer may hide the submenu if you select more than
  15 files.

To remove it, go to Settings and click "Remove" under "Right-click menu".
Do it BEFORE you delete the OutMark folder: otherwise the entries stay in
the menu and do not work. If you move the folder, open OutMark once and
it fixes the path of the entries. The same goes for a new version: when
you open it, it adds the entries that are missing from the menu.

If you have two copies of OutMark, the menu uses the one you opened last.
To go back to an older version, first remove the menu in the new one and
then add it in the old one: the old one does not know the newer entries,
and they would stay in the menu.


HOW TO UNINSTALL IT
-------------------

If you added the right-click menu, remove it first (see above).
Then delete the OutMark folder. It installs nothing else on your computer.


MORE INFORMATION
----------------

Project and source code: https://github.com/VVF2245/outmark
OutMark is free software under the AGPL-3.0 license (file LICENSE).
Third-party components are listed in THIRD-PARTY-LICENSES.html and NOTICE.
