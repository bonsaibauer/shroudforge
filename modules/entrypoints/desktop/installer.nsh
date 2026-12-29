!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "ShroudForge: updating the client runtime. Close Enshrouded to allow installation."
  ClearErrors
  ExecWait '"$INSTDIR\shroudforge-desktop.exe" --finish-installation' $0
  ${If} ${Errors}
  ${OrIf} $0 != 0
    MessageBox MB_ICONSTOP|MB_OK "ShroudForge Desktop was installed, but the client runtime update did not finish. Open ShroudForge Desktop to see the update error and resume the installation." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
!macroend
