; Windows keeps apps blocked after Mic Router is gone, so it unblocks them first. See
; src/uninstall.rs.
!macro NSIS_HOOK_PREUNINSTALL
  ; The uninstaller normally copies itself to a temporary folder. It only runs from here when a
  ; setup program is replacing this version, without saying it's an update. Treating it as one
  ; keeps apps blocked, and keeps starting with Windows.
  ${If} $EXEDIR == $INSTDIR
    StrCpy $UpdateMode 1
  ${EndIf}

  ${If} $UpdateMode <> 1
    ; Closed first, so it can't block anything again.
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    StrCpy $0 ""
    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      StrCpy $0 "--silent"
    ${EndIf}
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --before-uninstall $0' $1
    ${If} $1 = 1
      Abort
    ${EndIf}
  ${EndIf}
!macroend
