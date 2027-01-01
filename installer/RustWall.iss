; RustWall Windows Installer Script (Inno Setup 6)
; Compiles into dist\RustWall-Setup-v1.1.0.exe with Start Menu, Desktop Shortcut,
; Add/Remove Programs uninstaller, custom Rust logo icon, and optional Autostart.

#define AppName "RustWall"
#define AppVersion "2.10.0"
#define AppPublisher "RustWall Open Source"
#define AppExeName "RustWall.exe"

[Setup]
AppId={{8E92D341-F1B4-4A7C-9A02-6D1C3F8B4110}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=RustWall-Setup-v{#AppVersion}
SetupIconFile=..\assets\rustwall.ico
UninstallDisplayIcon={app}\{#AppExeName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
DisableProgramGroupPage=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &Desktop shortcut"; GroupDescription: "Additional options:"
Name: "autostart"; Description: "Start {#AppName} automatically with &Windows"; GroupDescription: "Additional options:"

[Files]
Source: "..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "RustWall"; ValueData: """{app}\{#AppExeName}"" --daemon-only"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Launch {#AppName} Studio"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\{#AppExeName}"; Parameters: "--exit"; Flags: runhidden skipifdoesntexist; RunOnceId: "StopRustWall"
