; Dr Oryx desktop shell installer (per-user, no admin). Contains the Tauri
; shell plus the bundled server exe used for offline local mode. Clones:
; rename product, regenerate AppId GUID.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

#define MyAppName "Dr Oryx Desktop"
#define MyAppExeName "app-ui.exe"

[Setup]
AppId={{1B604161-092F-4153-B9B0-20BFF44A01C0}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppPublisher=Dr Oryx
DefaultDirName={localappdata}\Programs\{#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\release-assets
OutputBaseFilename=DrOryxDesktop-Setup-v{#AppVersion}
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
Source: "..\release-assets\staging-desktop\app-ui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\release-assets\staging-desktop\app-server.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent
