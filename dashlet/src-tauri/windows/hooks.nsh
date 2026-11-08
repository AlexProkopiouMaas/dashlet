; Remove only the startup entry owned by this installed executable. A developer
; build or another installation may have registered a different path.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dashlet"
    ${If} $R0 == '$INSTDIR\dashlet.exe --autostart'
    ${OrIf} $R0 == '$\"$INSTDIR\dashlet.exe$\" --autostart'
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dashlet"
    ${EndIf}
  ${EndIf}
!macroend
