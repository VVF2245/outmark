; Hooks of the Windows installer, set in src-tauri/ci/windows-installer.conf.json.

; Before the program is deleted, it removes its right-click menu, which would point at a
; program that is gone, and remembers that it was there (`--uninstall-cleanup`). Installing a
; new version over an old one runs this too, and the new version puts the menu back.
; Skipped when the Tauri updater runs the uninstaller (/UPDATE): it does not delete the program.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall-cleanup'
  ${EndIf}
!macroend
