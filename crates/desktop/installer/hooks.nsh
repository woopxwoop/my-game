; Sets up and removes the play gate along with the app.

!macro GATE_TASK ACTION
  ${If} ${FileExists} "$INSTDIR\gate-task.ps1"
    nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\gate-task.ps1" ${ACTION}'
    Pop $0
  ${EndIf}
!macroend

; Updating: the running gate would keep its file locked.
!macro NSIS_HOOK_PREINSTALL
  !insertmacro GATE_TASK Stop
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro GATE_TASK Install
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro GATE_TASK Remove
!macroend
