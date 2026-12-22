; Keep the stock Tauri template. These hooks preserve our archive boundary
; and the install marker required by the desktop updater.
Var ProjectariumLegacyVersion

!macro NSIS_HOOK_PREINSTALL
  ; An update or reinstall must target the registered, marked copy.
  ReadRegStr $0 SHCTX "${UNINSTKEY}" "InstallLocation"
  StrCmp $0 "" pa_new
  StrCmp $0 "$INSTDIR" pa_existing
  StrCmp $0 '$\"$INSTDIR$\"' pa_existing pa_invalid

  pa_existing:
    IfFileExists "$INSTDIR\.projectarium-install" 0 pa_invalid
    ReadRegStr $ProjectariumLegacyVersion SHCTX "${UNINSTKEY}" "DisplayVersion"
    Goto pa_owned

  pa_new:
    StrCmp $UpdateMode 1 pa_invalid
    ; Fresh setup must not mix its files with an unrelated directory.
    ClearErrors
    FindFirst $0 $1 "$INSTDIR\*.*"
    IfErrors pa_owned
  pa_next:
    StrCmp $1 "." pa_advance
    StrCmp $1 ".." pa_advance
    FindClose $0
    Goto pa_invalid
  pa_advance:
    ClearErrors
    FindNext $0 $1
    IfErrors pa_empty pa_next
  pa_empty:
    FindClose $0
    Goto pa_owned

  pa_invalid:
    SetErrorLevel 2
    Abort "Choose an empty folder or the existing Projectarium installation."
  pa_owned:
    ClearErrors
!macroend

!macro NSIS_HOOK_POSTINSTALL
  FileOpen $0 "$INSTDIR\.projectarium-install" w
  IfErrors pa_marker_error
  FileWrite $0 "tauri-nsis$\r$\n"
  FileClose $0
  Goto pa_marker_done
  pa_marker_error:
    SetErrorLevel 2
    Abort "Could not record the Projectarium installation."
  pa_marker_done:
    ; v0.3.0's installer owned this version receipt. The stock installer
    ; reports its version in Apps and does not write a replacement receipt.
    ${If} $ProjectariumLegacyVersion == "0.3.0"
      Delete "$INSTDIR\version.txt"
    ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; The catalog and Archives must never be removed by the stock optional
  ; Delete App Data branch, even when invoked with /DELETEAPPDATA.
  StrCpy $DeleteAppDataCheckboxState 0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\.projectarium-install"
  RMDir "$INSTDIR"
  ; Keep catalog data but discard the installer-owned location for this copy.
  ReadRegStr $0 SHCTX "${MANUPRODUCTKEY}" ""
  ${If} $0 == "$INSTDIR"
    DeleteRegValue SHCTX "${MANUPRODUCTKEY}" ""
    DeleteRegKey /ifempty SHCTX "${MANUPRODUCTKEY}"
  ${EndIf}
!macroend
