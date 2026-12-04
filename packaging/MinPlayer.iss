; Giữ AppId cố định để các bản thử cập nhật đúng bản cài theo tài khoản.
[Setup]
AppId={{C2B7AB82-B753-4D14-A8AA-278FCA44AAF5}
AppName=MinPlayer
AppVersion={#BuildVersion}
AppPublisher=MinPlayer
DefaultDirName={localappdata}\Programs\MinPlayer
DefaultGroupName=MinPlayer
UninstallDisplayIcon={app}\MinPlayer.exe
PrivilegesRequired=lowest
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.22000
OutputDir={#OutputPath}
OutputBaseFilename=MinPlayer-{#BuildVersion}-win-x64
VersionInfoVersion={#FileVersion}
VersionInfoProductTextVersion={#BuildVersion}
SetupIconFile={#AppIcon}
WizardStyle=modern dark polar
Compression=lzma2
SolidCompression=yes
DisableProgramGroupPage=yes
AllowNoIcons=yes
ShowLanguageDialog=no
RestartApplications=no
#ifdef MinPlayerReleaseSigning
SignTool=MinPlayerRelease
SignedUninstaller=yes
#endif

[Languages]
Name: "vi"; MessagesFile: "{#LanguageFile}"

[Files]
Source: "{#PublishPath}\*"; DestDir: "{app}"; Excludes: "*.pdb"; Flags: ignoreversion recursesubdirs createallsubdirs

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Icons]
Name: "{autoprograms}\MinPlayer"; Filename: "{app}\MinPlayer.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\MinPlayer"; Filename: "{app}\MinPlayer.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\MinPlayer.exe"; WorkingDir: "{app}"; Description: "{cm:LaunchProgram,MinPlayer}"; Flags: nowait postinstall skipifsilent
