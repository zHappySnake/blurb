; Windows installer (NSIS). Installs for the current user, so neither it nor the app's own updates
; need administrator rights.
;   makensis -DVERSION=1.2.3 -DPROGRAM=/path/to/blurb.exe -DOUTPUT=/path/to/install.exe install.nsi

Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"

Var Program

; From the old name, so installing over an earlier version doesn't list the app twice.
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\vrcosc"

Name "Blurb"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\Blurb"
; Install over an earlier installation.
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Blurb"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Blurb installer"
VIAddVersionKey "LegalCopyright" ""

!define MUI_ICON "${__FILEDIR__}/../icons/blurb.ico"
!define MUI_UNICON "${__FILEDIR__}/../icons/blurb.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\$Program"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Add a desktop shortcut"
!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION AddDesktopShortcut

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Give a shortcut from before the new name that name.
!macro RenameShortcut FOLDER
    IfFileExists "${FOLDER}\vrcosc.lnk" 0 +3
        Delete "${FOLDER}\Blurb.lnk"
        Rename "${FOLDER}\vrcosc.lnk" "${FOLDER}\Blurb.lnk"
!macroend

Section
    SetOutPath "$INSTDIR"
    ; An install from when the app was called vrcosc keeps its file name, so pins still work.
    StrCpy $Program "blurb.exe"
    IfFileExists "$INSTDIR\vrcosc.exe" 0 +2
        StrCpy $Program "vrcosc.exe"
    !insertmacro RenameShortcut "$SMPROGRAMS"
    !insertmacro RenameShortcut "$DESKTOP"
    ; A running program can't be overwritten, but it can be renamed. The app deletes the .old file
    ; when it starts, as after its own updates.
    Delete "$INSTDIR\$Program.old"
    Rename "$INSTDIR\$Program" "$INSTDIR\$Program.old"
    File "/oname=$Program" "${PROGRAM}"
    Delete "$INSTDIR\$Program.old"
    WriteUninstaller "$INSTDIR\uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Blurb.lnk" "$INSTDIR\$Program"

    ; No DisplayVersion: it would be wrong after the app updates itself.
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Blurb"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\$Program"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/zHappySnake/vrcosctextthingymabob"
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Function AddDesktopShortcut
    CreateShortcut "$DESKTOP\Blurb.lnk" "$INSTDIR\$Program"
FunctionEnd

; Messages and settings in %APPDATA%\blurb (or \vrcosc, from the old name) stay.
Section "Uninstall"
    retry:
    ClearErrors
    Delete "$INSTDIR\blurb.exe"
    Delete "$INSTDIR\vrcosc.exe"
    IfErrors 0 deleted
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Can't delete Blurb. Close it and try again." /SD IDCANCEL IDRETRY retry
        SetErrorLevel 1
        Quit
    deleted:
    Delete "$INSTDIR\blurb.exe.old"
    Delete "$INSTDIR\blurb.exe.new"
    Delete "$INSTDIR\vrcosc.exe.old"
    Delete "$INSTDIR\vrcosc.exe.new"
    Delete "$INSTDIR\uninstall.exe"
    ; Only if it's empty, as people can pick any folder.
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\Blurb.lnk"
    Delete "$DESKTOP\Blurb.lnk"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd
