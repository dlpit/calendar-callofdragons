; NSIS hooks for the Calendar Callofdragons installer (ASCII only: NSIS reads .nsh without BOM as ANSI).
; The Run value name "Calendar Callofdragons" is set in src-tauri/src/main.rs (AUTOSTART_NAME),
; the exe name in tauri.conf.json (mainBinaryName).

; After install: the old app (named "Moc", 0.3.0 and older) wrote its own "start with Windows" entry.
; Carry the choice over to the new name, then drop the old entry so Windows does not try to start a
; removed moc.exe at login. Same command line format as tauri-plugin-autostart writes.
!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Moc"
  ${If} $0 != ""
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Calendar Callofdragons" '"$INSTDIR\calendar-callofdragons.exe" --minimized'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Moc"
  ${EndIf}
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Moc"
!macroend

; On a real uninstall (not an upgrade) remove the "start with Windows" entry the app wrote.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Calendar Callofdragons"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Calendar Callofdragons"
  ${EndIf}
!macroend
