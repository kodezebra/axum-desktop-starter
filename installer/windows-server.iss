; Notes server installer (per-user, no admin). The server is one exe with
; the UI embedded; all data lives in the OS app-data dir and is kept on
; uninstall/upgrade. Clones: rename product, regenerate AppId GUID.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

#define MyAppName "Notes"
#define MyAppExeName "app-server.exe"

[Setup]
AppId={{B65F5948-330B-4D86-970E-2FED061609C1}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppPublisher=Notes
DefaultDirName={localappdata}\Programs\{#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\release-assets
OutputBaseFilename=Notes-Setup-v{#AppVersion}
Compression=lzma
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: checkedonce

[Files]
Source: "..\release-assets\staging\app-server.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent
