; MinPlayer v4 — Pure Rust GPUI 0.3 (MinDesign v4 Aether Studio Pro · Borealis Emerald)
; Per-User Zero-UAC NSIS Installer — 100% compatible with:
;   1. Interactive GUI install (Vietnamese & English)
;   2. All-in-One Offline MinPlayerSetup GPUI (`/S /D=<target_dir>`)
;   3. Pure Rust Ed25519 Auto-Updater (`/S /R` -> silent upgrade + relaunch)
;   4. Legacy Tauri v1.x Passive Auto-Updater (`/P` -> silent upgrade + relaunch)
Unicode True
!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!insertmacro GetParameters
!insertmacro GetOptions

!macro SafePrepareOverwrite FILE_PATH
    Delete "${FILE_PATH}.old.*"
    ${If} ${FileExists} "${FILE_PATH}"
        ClearErrors
        Delete "${FILE_PATH}"
        ${If} ${FileExists} "${FILE_PATH}"
            DetailPrint "File locked, staging side-by-side replacement: ${FILE_PATH}"
            System::Call 'kernel32::GetTickCount() i .r0'
            Rename "${FILE_PATH}" "${FILE_PATH}.old.$0"
            Delete /REBOOTOK "${FILE_PATH}.old.$0"
            ClearErrors
        ${EndIf}
    ${EndIf}
!macroend

!define APP_NAME "MinPlayer"
!ifndef APP_VERSION
  !define APP_VERSION "4.2.0"
!endif
!define APP_PUBLISHER "Phan Quốc Minh · MinStudio"
!define APP_EXE "MinPlayer.exe"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}"

Var AutoRelaunch

Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\dist-release\MinPlayer_${APP_VERSION}_x64-setup.exe"
InstallDir "$LOCALAPPDATA\${APP_NAME}"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\icons\icon.ico"
!define MUI_UNICON "..\assets\icons\icon.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "assets\nsis-header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "assets\nsis-uninstaller-header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "assets\nsis-sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "assets\nsis-sidebar.bmp"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "English"

Function .onInit
    ${IfNot} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "MinPlayer requires 64-bit Windows 10/11 (x64)."
        Abort
    ${EndIf}

    StrCpy $AutoRelaunch "0"
    ${GetParameters} $R0

    ClearErrors
    ${GetOptions} $R0 "/R" $R1
    ${IfNot} ${Errors}
        StrCpy $AutoRelaunch "1"
    ${EndIf}

    ; Legacy Tauri v1.x passive auto-updater passes /P (without /S)
    ClearErrors
    ${GetOptions} $R0 "/P" $R1
    ${IfNot} ${Errors}
        StrCpy $AutoRelaunch "1"
        SetSilent silent
    ${EndIf}

    SetRegView 64
    SetShellVarContext current
FunctionEnd

Function un.onInit
    SetRegView 64
    SetShellVarContext current
FunctionEnd

Section "MinPlayer v4 Pure Rust GPUI" SecMain
    SectionIn RO

    DetailPrint "Stopping running MinPlayer processes (if any)..."
    nsExec::ExecToLog 'taskkill /IM "${APP_EXE}" /T /F'
    Sleep 350

    ; Clean legacy WebView2 loader artifacts when upgrading from Tauri v1.x
    Delete "$INSTDIR\WebView2Loader.dll"

    !insertmacro SafePrepareOverwrite "$INSTDIR\${APP_EXE}"

    SetOutPath "$INSTDIR"
    File /r "..\dist-release\publish\*.*"

    CreateDirectory "$SMPROGRAMS\${APP_NAME}"
    CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
    CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0

    WriteUninstaller "$INSTDIR\Uninstall.exe"

    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0

    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

    ; Register Windows Open With per-user media file associations (12 formats, zero UAC)
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}" "FriendlyAppName" "MinPlayer v4 — Aether Studio Pro"
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\DefaultIcon" "" '"$INSTDIR\${APP_EXE}",0'
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".mp3" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".flac" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".wav" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".ogg" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".opus" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".m4a" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".aac" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".mp4" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".mkv" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".webm" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".avi" ""
    WriteRegStr HKCU "Software\Classes\Applications\${APP_EXE}\SupportedTypes" ".mov" ""

    WriteRegStr HKCU "Software\Classes\MinPlayer.MediaFile" "" "MinPlayer Media File"
    WriteRegStr HKCU "Software\Classes\MinPlayer.MediaFile\DefaultIcon" "" '"$INSTDIR\${APP_EXE}",0'
    WriteRegStr HKCU "Software\Classes\MinPlayer.MediaFile\shell\open\command" "" '"$INSTDIR\${APP_EXE}" "%1"'

    WriteRegStr HKCU "Software\Classes\.mp3\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.flac\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.wav\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.ogg\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.opus\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.m4a\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.aac\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.mp4\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.mkv\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.webm\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.avi\OpenWithProgids" "MinPlayer.MediaFile" ""
    WriteRegStr HKCU "Software\Classes\.mov\OpenWithProgids" "MinPlayer.MediaFile" ""
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

    ${If} $AutoRelaunch == "1"
        Exec '"$INSTDIR\${APP_EXE}"'
    ${EndIf}
SectionEnd

Section "Uninstall"
    DetailPrint "Stopping running MinPlayer processes (if any)..."
    nsExec::ExecToLog 'taskkill /IM "${APP_EXE}" /T /F'
    Sleep 350

    Delete "$DESKTOP\${APP_NAME}.lnk"
    RMDir /r "$SMPROGRAMS\${APP_NAME}"

    Delete /REBOOTOK "$INSTDIR\${APP_EXE}"
    Delete /REBOOTOK "$INSTDIR\Uninstall.exe"
    Delete /REBOOTOK "$INSTDIR\*.dll"
    Delete /REBOOTOK "$INSTDIR\*.old.*"
    RMDir "$INSTDIR"

    DeleteRegKey HKCU "${UNINST_KEY}"
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APP_NAME}"

    ; Clean Windows Open With per-user media file associations (12 formats)
    DeleteRegKey HKCU "Software\Classes\Applications\${APP_EXE}"
    DeleteRegKey HKCU "Software\Classes\MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.mp3\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.flac\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.wav\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.ogg\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.opus\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.m4a\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.aac\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.mp4\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.mkv\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.webm\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.avi\OpenWithProgids" "MinPlayer.MediaFile"
    DeleteRegValue HKCU "Software\Classes\.mov\OpenWithProgids" "MinPlayer.MediaFile"
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
