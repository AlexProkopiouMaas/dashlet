; Tauri removes the product's Run value during a full uninstall. Preserve a
; registration belonging to another installation or a developer build.
Var DashletForeignStartup
!macro NSIS_HOOK_PREUNINSTALL
  StrCpy $DashletForeignStartup ""
  ${If} $UpdateMode <> 1
    ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dashlet"
    ${If} $R0 != ""
    ${AndIf} $R0 != '$INSTDIR\dashlet.exe --autostart'
    ${AndIf} $R0 != '$\"$INSTDIR\dashlet.exe$\" --autostart'
      StrCpy $DashletForeignStartup $R0
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DashletForeignStartup != ""
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Dashlet" $DashletForeignStartup
  ${EndIf}
!macroend
