; Preserve electron-builder's association registration, with fully quoted paths.
; Its v26 command quotes %1 but leaves $appExe unquoted.
!macro customInstall
  WriteRegStr SHELL_CONTEXT "Software\Classes\FreeInk.Notebook\shell\open\command" "" '"$appExe" "%1"'
  WriteRegStr SHELL_CONTEXT "Software\Classes\FreeInk.Notebook\DefaultIcon" "" '"$appExe",0'
!macroend

; The native app that bridge.js installed goes too, but not when an update replaces this one or
; when it has its own installer (freeink-rs/installer/windows.iss). Notes are kept.
!macro customUnInstall
  ${ifNot} ${isUpdated}
  ${andIfNot} ${FileExists} "$LOCALAPPDATA\FreeInk Native\unins000.exe"
    nsExec::Exec 'taskkill /IM FreeInk.exe' ; asks it to close, so it can still save
    Pop $0
    Sleep 2000
    RMDir /r "$LOCALAPPDATA\FreeInk Native"
  ${endIf}
!macroend
