; MinPlayer Pure Rust Native Iced 0.14 (MinDesign v3.2 Option 4: Tactile Aurora Glass)
; Per-User Zero-UAC NSIS Installer — 100% compatible with:
;   1. Interactive GUI install (Vietnamese & English)
;   2. All-in-One Offline Aurora Setup Bootstrapper (`/S /D=<target_dir>`)
;   3. Pure Rust v2.x Ed25519 Auto-Updater (`/S /R` -> silent upgrade + relaunch)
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
  !define APP_VERSION "2.0.0"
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
!define MUI_ICON "..\src-tauri\icons\setup-icon.ico"
!define MUI_UNICON "..\src-tauri\icons\uninstall-icon.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "..\src-tauri\icons\nsis-header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "..\src-tauri\icons\nsis-uninstaller-header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "..\src-tauri\icons\nsis-sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "..\src-tauri\icons\nsis-sidebar.bmp"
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

Section "MinPlayer Pure Rust Native (Iced 0.14)" SecMain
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
SectionEnd
