OutMark for Mac
===============

OutMark converts PDF to Markdown or Word, and Markdown to PDF, on your
computer.
It needs no internet and no account, and your documents never leave your
computer.


HOW TO OPEN IT
--------------

1. Double-click the .zip file to unzip it.

2. Drag "OutMark" into the Applications folder.

3. Open "OutMark" from Applications with a double-click.

4. The first time, the Mac will say it cannot check the app and will not
   open it. It appears because OutMark has no paid Apple signature, not
   because a virus was found. Do this only if the app came from someone
   you trust or from the official project page (the address is at the end
   of this text). To allow it:
     - Close the warning with "Done" or "OK". Do not move it to the Trash.
     - Open "System Settings" and go to "Privacy & Security".
     - Scroll down to "Security". You will see a message about OutMark.
     - Click "Open Anyway" and confirm with your password or Touch ID.

   You only need to do this once.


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

- The Mac says the app "is damaged": this is usually not true, it is
  another form of the security warning. If you trust whoever gave it to
  you, open the Terminal app, paste this line and press Return:

  xattr -dr com.apple.quarantine /Applications/OutMark.app

  Then open OutMark again. If you are unsure, ask for help first.


HOW TO UNINSTALL IT
-------------------

Drag "OutMark" from Applications to the Trash.


MORE INFORMATION
----------------

Project and source code: https://github.com/VVF2245/outmark
OutMark is free software under the AGPL-3.0 license (file LICENSE).
Third-party components are listed in THIRD-PARTY-LICENSES.html and NOTICE.
