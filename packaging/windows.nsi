; Build with makensis /DVERSION=... /DBIN=... /DOUTPUT=... windows.nsi
; A per-user install. Never register a service, run the payload, download
; prerequisites or touch catalog data. Outside the program folder it adds one
; Start menu shortcut and one Installed apps entry; /NOSHORTCUT skips both.
Unicode true
RequestExecutionLevel user
!include "FileFunc.nsh"
!include "WordFunc.nsh"
!define DEFAULT "$LOCALAPPDATA\Programs\Projectarium"
!define MARKER ".projectarium-install"
!define STAGE "$INSTDIR\.projectarium-setup"
!define SHORTCUT "$SMPROGRAMS\Projectarium.lnk"
!define APPS "Software\Microsoft\Windows\CurrentVersion\Uninstall\Projectarium"

Icon "..\desktop\icons\icon.ico"
UninstallIcon "..\desktop\icons\icon.ico"
!ifdef SIGN_COMMAND
  ; Caller supplies the full signing command with a quoted "%1" placeholder.
  !uninstfinalize '${SIGN_COMMAND}' = 0
!endif
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "Projectarium"
VIAddVersionKey /LANG=1033 "FileDescription" "Projectarium offline installer"
VIAddVersionKey /LANG=1033 "LegalCopyright" "Copyright (c) 2026 Eric Zimmerman"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
Name "Projectarium ${VERSION}"
OutFile "${OUTPUT}"
InstallDir "${DEFAULT}"
SetCompressor /SOLID lzma
SetCompressorDictSize 16
CRCCheck force
AllowSkipFiles off
ShowInstDetails show
ShowUninstDetails show
UninstallText "This removes the program. Your project list, archives and settings stay in $LOCALAPPDATA\com.echozed.projectarium. Archives may be the only copy of a project: move them somewhere safe before deleting that folder."
PageEx directory
  PageCallbacks SkipUpdateDirectory
PageExEnd
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Var Installed
Var Owned
Var Bundle
Var Integrate
Var IsUpdate

; Fail closed on files, reparse points and inaccessible components. Only
; missing components may be created, and only on a local fixed drive.
!macro directoryCheck PREFIX
Function ${PREFIX}CheckDirectory
  StrCpy $0 $INSTDIR
  StrCpy $1 $0 2 1
  StrCmp $1 ":\" 0 invalid
  StrLen $1 $0
  IntCmp $1 210 +1 +1 invalid
  StrCpy $1 $0 3
  StrCmp $0 $1 invalid
  System::Call 'kernel32::GetDriveTypeW(w r1) i.r2'
  IntCmp $2 3 inspect invalid invalid
inspect:
  Call ${PREFIX}CheckAncestor
  Return
invalid:
  SetErrors
FunctionEnd

; Validate each parent before probing its child.
Function ${PREFIX}CheckAncestor
  Push $0
  ${GetParent} "$0" $0
  StrLen $1 $0
  IntCmp $1 2 root invalidParent recurse
recurse:
  Call ${PREFIX}CheckAncestor
  IfErrors invalidParent
root:
  Pop $0
  System::Call 'kernel32::GetFileAttributesW(w r0) i.r2 ?e'
  Pop $3
  IntCmp $2 -1 missing
  IntOp $2 $2 & 0x410
  IntCmp $2 0x10 parent invalid invalid
missing:
  StrCmp $3 2 parent
  StrCmp $3 3 0 invalid
invalidParent:
  Pop $0
invalid:
  SetErrors
  Return
parent:
  ClearErrors
FunctionEnd

; Opening every member exclusively before the first rename catches a
; running application or busy file. Never write through an existing file.
Function ${PREFIX}CheckFile
  System::Call 'kernel32::GetFileAttributesW(w r0) i.r1'
  IntOp $1 $1 & 0x411
  IntCmp $1 0 +1 invalid invalid
  System::Call 'kernel32::CreateFileW(w r0, i 0x80010000, i 0, p 0, i 3, i 0x00200000, p 0) p.r1'
  StrCmp $1 -1 invalid
  System::Call 'kernel32::CloseHandle(p r1)'
  ClearErrors
  Return
invalid:
  SetErrors
FunctionEnd

 ; CRCs detect accidental replacement, not hostile modification of the marker.
Function ${PREFIX}Fingerprint
  System::Call 'kernel32::CreateFileW(w r0, i 0x80000000, i 0, p 0, i 3, i 0x00200000, p 0) p.r1'
  StrCmp $1 -1 failed
  System::Alloc 65536
  Pop $2
  StrCmp $2 0 noMemory
  StrCpy $4 0
chunk:
  System::Call 'kernel32::ReadFile(p r1, p r2, i 65536, *i .r3, p 0) i.r5'
  StrCmp $5 0 interrupted
  StrCmp $3 0 complete
  System::Call 'ntdll::RtlComputeCrc32(i r4, p r2, i r3) i.r4'
  Goto chunk
complete:
  System::Free $2
  System::Call 'kernel32::CloseHandle(p r1)'
  ClearErrors
  Return
interrupted:
  System::Free $2
noMemory:
  System::Call 'kernel32::CloseHandle(p r1)'
failed:
  SetErrors
FunctionEnd

Function ${PREFIX}BundleCRC
  StrCpy $0 "$Bundle\projectarium.exe"
  Call ${PREFIX}Fingerprint
  IfErrors failed
  StrCpy $R0 $4
  StrCpy $0 "$Bundle\projectarium-desktop.exe"
  Call ${PREFIX}Fingerprint
  IfErrors failed
  StrCpy $R1 $4
  StrCpy $0 "$Bundle\Uninstall.exe"
  Call ${PREFIX}Fingerprint
  IfErrors failed
  StrCpy $R2 $4
  ClearErrors
  Return
failed:
  SetErrors
FunctionEnd

Function ${PREFIX}CheckOwnership
  StrCpy $0 "$INSTDIR\${MARKER}"
  Call ${PREFIX}CheckFile
  IfErrors invalid
  StrCpy $0 "$INSTDIR\version.txt"
  Call ${PREFIX}CheckFile
  IfErrors invalid
  StrCpy $0 "$INSTDIR\projectarium.exe"
  Call ${PREFIX}CheckFile
  IfErrors invalid
  StrCpy $0 "$INSTDIR\projectarium-desktop.exe"
  Call ${PREFIX}CheckFile
  IfErrors invalid
  StrCpy $0 "$INSTDIR\Uninstall.exe"
  Call ${PREFIX}CheckFile
  IfErrors invalid
  FileOpen $0 "$INSTDIR\version.txt" r
  IfErrors invalid
  FileRead $0 $Installed
  FileSeek $0 0 END $1
  FileClose $0
  StrLen $2 $Installed
  StrCmp $2 $1 0 invalid
  ; The marker check below ties this version to the installed files.
  StrCpy $Bundle "$INSTDIR"
  Call ${PREFIX}BundleCRC
  IfErrors invalid
  FileOpen $0 "$INSTDIR\${MARKER}" r
  IfErrors invalid
  FileRead $0 $2
  FileSeek $0 0 END $1
  FileClose $0
  StrLen $3 $2
  StrCmp $3 $1 0 invalid
  StrCmpS $2 "Projectarium per-user bundle v1 $Installed $R0 $R1 $R2" 0 invalid
  ClearErrors
  Return
invalid:
  SetErrors
FunctionEnd
!macroend
!insertmacro directoryCheck ""
!insertmacro directoryCheck "un."

; Compile-time interruption fixtures only. Production has no runtime switch.
!macro interrupt PHASE
  !ifdef PA_TEST_INTERRUPT
    !if "${PA_TEST_INTERRUPT}" == "${PHASE}"
      System::Call 'kernel32::ExitProcess(i 73)'
    !endif
  !endif
!macroend

!macro refusePartial
  System::Call 'kernel32::GetFileAttributesW(w "${STAGE}") i.r0 ?e'
  Pop $1
  IntCmp $0 -1 absent interrupted interrupted
absent:
  StrCmp $1 2 clearStage
  Goto failed
interrupted:
  SetErrorLevel 2
  MessageBox MB_ICONSTOP|MB_OK "Setup appears to have been interrupted. Preserve this folder including .projectarium-setup. Do not launch files from it. Run setup in a fresh empty folder." /SD IDOK
  Abort
clearStage:
!macroend

; MoveFileW never replaces a file. A fresh private staging directory keeps
; old files intact until all new members have reached their final names.
!macro move FROM TO FAILED
  System::Call 'kernel32::MoveFileW(w "${FROM}", w "${TO}") i.r6'
  StrCmp $6 0 ${FAILED}
!macroend
!macro restore FILE
  IfFileExists "${STAGE}\old-${FILE}" 0 +2
  System::Call 'kernel32::MoveFileW(w "${STAGE}\old-${FILE}", w "$INSTDIR\${FILE}") i.r6'
!macroend
!macro discard FILE
  Delete "${STAGE}\${FILE}"
!macroend

Function SkipUpdateDirectory
  StrCmp $IsUpdate 1 0 +2
  Abort
FunctionEnd

Function .onInit
  StrCpy $IsUpdate 0
  StrCpy $Integrate 1
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/NOSHORTCUT" $1
  IfErrors +2
  StrCpy $Integrate 0
  ClearErrors
  ; Tauri supplies /UPDATE and an explicit /D= (last). Never create an
  ; installation on this path: it must already contain our marker.
  ${GetOptions} $0 "/UPDATE" $1
  IfErrors notUpdate
  StrCpy $IsUpdate 1
  IfFileExists "$INSTDIR\${MARKER}" notUpdate
  SetErrorLevel 2
  Abort
notUpdate:
  ClearErrors
  ; A missing or misparsed /D= must never silently target the default.
  IfSilent 0 done
  StrCmp $INSTDIR "${DEFAULT}" 0 done
  SetErrorLevel 2
  Abort
done:
FunctionEnd

Section "Projectarium"
  SetErrorLevel 2
  Call CheckDirectory
  IfErrors failed
  StrCmp $IsUpdate 1 0 +2
  IfFileExists "$INSTDIR\${MARKER}" 0 failed
  CreateDirectory "$INSTDIR"
  IfErrors failed
  Call CheckDirectory
  IfErrors failed
  !insertmacro refusePartial
  StrCpy $Owned 0
  FindFirst $0 $1 "$INSTDIR\*"
  IfErrors failed
next:
  StrCmp $1 "" endList
  StrCmp $1 "." more
  StrCmp $1 ".." more
  StrCmpS $1 "${MARKER}" member
  StrCmpS $1 "version.txt" member
  StrCmpS $1 "projectarium.exe" member
  StrCmpS $1 "projectarium-desktop.exe" member
  StrCmpS $1 "Uninstall.exe" member
  FindClose $0
  Goto failed
member:
  StrCpy $Owned 1
more:
  FindNext $0 $1
  Goto next
endList:
  FindClose $0
  ClearErrors
  StrCmp $Owned 0 0 +2
  StrCmp $IsUpdate 1 failed stage
  Call CheckOwnership
  IfErrors failed
  ${VersionCompare} "$Installed" "${VERSION}" $0
  StrCmp $0 1 failed
stage:
  System::Call 'kernel32::CreateDirectoryW(w "${STAGE}", p 0) i.r0'
  StrCmp $0 0 failed
  SetOutPath "${STAGE}"
  IfErrors discardNew
  File "${BIN}\projectarium.exe"
  File "${BIN}\projectarium-desktop.exe"
  WriteUninstaller "${STAGE}\Uninstall.exe"
  IfErrors discardNew
  FileOpen $0 "${STAGE}\version.txt" w
  IfErrors discardNew
  FileWrite $0 "${VERSION}"
  FileClose $0
  IfErrors discardNew
  StrCpy $Bundle "${STAGE}"
  Call BundleCRC
  IfErrors discardNew
  FileOpen $0 "${STAGE}\${MARKER}" w
  IfErrors discardNew
  FileWrite $0 "Projectarium per-user bundle v1 ${VERSION} $R0 $R1 $R2"
  FileClose $0
  IfErrors discardNew
  SetOutPath "$INSTDIR"
  StrCmp $Owned 0 publish
  !insertmacro move "$INSTDIR\projectarium.exe" "${STAGE}\old-projectarium.exe" rollback
  !insertmacro interrupt backup
  !insertmacro move "$INSTDIR\projectarium-desktop.exe" "${STAGE}\old-projectarium-desktop.exe" rollback
  !insertmacro move "$INSTDIR\Uninstall.exe" "${STAGE}\old-Uninstall.exe" rollback
  !insertmacro move "$INSTDIR\version.txt" "${STAGE}\old-version.txt" rollback
  !insertmacro move "$INSTDIR\${MARKER}" "${STAGE}\old-${MARKER}" rollback
publish:
  !insertmacro move "${STAGE}\projectarium.exe" "$INSTDIR\projectarium.exe" rollback
  !insertmacro interrupt publish
  !insertmacro move "${STAGE}\projectarium-desktop.exe" "$INSTDIR\projectarium-desktop.exe" undoCLI
  !insertmacro move "${STAGE}\Uninstall.exe" "$INSTDIR\Uninstall.exe" undoDesktop
  !insertmacro move "${STAGE}\version.txt" "$INSTDIR\version.txt" undoUninstall
  !insertmacro move "${STAGE}\${MARKER}" "$INSTDIR\${MARKER}" undoVersion
  StrCmp $Owned 0 complete
  !insertmacro interrupt cleanup
  !insertmacro discard "old-projectarium.exe"
  !insertmacro discard "old-projectarium-desktop.exe"
  !insertmacro discard "old-Uninstall.exe"
  !insertmacro discard "old-version.txt"
  !insertmacro discard "old-${MARKER}"
complete:
  ClearErrors
  RMDir "${STAGE}"
  IfErrors failed
  SetErrorLevel 0
  StrCmp $Integrate 1 0 done
  ; The program is installed. A missing shortcut or entry is not a failure.
  CreateShortCut "${SHORTCUT}" "$INSTDIR\projectarium-desktop.exe"
  WriteRegStr HKCU "${APPS}" "DisplayName" "Projectarium"
  WriteRegStr HKCU "${APPS}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${APPS}" "Publisher" "Eric Zimmerman"
  WriteRegStr HKCU "${APPS}" "URLInfoAbout" "https://github.com/echozulucode/projectarium"
  WriteRegStr HKCU "${APPS}" "DisplayIcon" "$INSTDIR\projectarium-desktop.exe"
  WriteRegStr HKCU "${APPS}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${APPS}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${APPS}" "NoModify" 1
  WriteRegDWORD HKCU "${APPS}" "NoRepair" 1
  ClearErrors
  Goto done
undoVersion:
  !insertmacro move "$INSTDIR\version.txt" "${STAGE}\version.txt" rollback
undoUninstall:
  !insertmacro move "$INSTDIR\Uninstall.exe" "${STAGE}\Uninstall.exe" rollback
undoDesktop:
  !insertmacro move "$INSTDIR\projectarium-desktop.exe" "${STAGE}\projectarium-desktop.exe" rollback
undoCLI:
  !insertmacro move "$INSTDIR\projectarium.exe" "${STAGE}\projectarium.exe" rollback
rollback:
  !insertmacro restore "projectarium.exe"
  !insertmacro restore "projectarium-desktop.exe"
  !insertmacro restore "Uninstall.exe"
  !insertmacro restore "version.txt"
  !insertmacro restore "${MARKER}"
discardNew:
  SetOutPath "$INSTDIR"
  !insertmacro discard "projectarium.exe"
  !insertmacro discard "projectarium-desktop.exe"
  !insertmacro discard "Uninstall.exe"
  !insertmacro discard "version.txt"
  !insertmacro discard "${MARKER}"
  RMDir "${STAGE}"
failed:
  SetErrorLevel 2
  MessageBox MB_ICONSTOP|MB_OK "Setup could not safely install here. Close Projectarium and choose an empty directory or a supported earlier installation." /SD IDOK
  Abort
done:
SectionEnd

Section "Uninstall"
  SetErrorLevel 2
  Call un.CheckDirectory
  IfErrors failed
  !insertmacro refusePartial
  Call un.CheckOwnership
  IfErrors failed
  StrCmpS $Installed "${VERSION}" 0 failed
  SetOutPath "$TEMP"
  ClearErrors
  Delete "$INSTDIR\projectarium.exe"
  Delete "$INSTDIR\projectarium-desktop.exe"
  Delete "$INSTDIR\version.txt"
  Delete "$INSTDIR\${MARKER}"
  Delete "$INSTDIR\Uninstall.exe"
  IfErrors failed
  ; Leave any unrelated files in place. Never recurse.
  RMDir "$INSTDIR"
  ; Only when they belong to this copy, not to another installation.
  ReadRegStr $0 HKCU "${APPS}" "InstallLocation"
  StrCmp $0 "$INSTDIR" 0 kept
  DeleteRegKey HKCU "${APPS}"
  ; The Start menu can hold a new shortcut open for a moment.
  StrCpy $1 0
shortcut:
  ClearErrors
  Delete "${SHORTCUT}"
  IfErrors 0 kept
  IntOp $1 $1 + 1
  Sleep 250
  IntCmp $1 20 0 shortcut 0
kept:
  ClearErrors
  SetErrorLevel 0
  Goto done
failed:
  SetErrorLevel 2
  MessageBox MB_ICONSTOP|MB_OK "Uninstall refused. Check the installation directory and close Projectarium." /SD IDOK
  Abort
done:
SectionEnd
