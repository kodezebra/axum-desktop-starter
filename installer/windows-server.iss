; Dr Oryx server installer (machine-wide host install, admin required so
; Setup can add the firewall rule). The server is one exe with the UI
; embedded; all data lives in the OS app-data dir and is kept on
; uninstall/upgrade. Accepting the default tasks makes the host reachable
; from a browser on the private network with no manual steps: a
; Private-profile firewall rule for this exe, a Start-with-Windows
; shortcut, and a postinstall --lan launch (the server saves LAN mode into
; its own config.json, so later plain launches stay LAN-accessible).
; Clones: rename product, regenerate AppId GUID, and update DefaultPort
; below (scripts/clone_app.py rewrites it).

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

#define MyAppName "Dr Oryx"
#define MyAppExeName "app-server.exe"

[Setup]
AppId={{B65F5948-330B-4D86-970E-2FED061609C1}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppPublisher=Dr Oryx
DefaultDirName={autopf}\{#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=admin
OutputDir=..\release-assets
OutputBaseFilename=DrOryx-Setup-v{#AppVersion}
Compression=lzma
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\crates\app\app-icon.ico
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: checkedonce
Name: "lanaccess"; Description: "Let other computers on this private network open this host in a browser"; GroupDescription: "Host access:"; Flags: checkedonce
Name: "autostart"; Description: "Start the host automatically at Windows sign-in"; GroupDescription: "Host access:"; Flags: checkedonce

[Files]
Source: "..\release-assets\staging\app-server.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; IconIndex: 0
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; IconIndex: 0; Tasks: desktopicon
Name: "{userstartup}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; IconIndex: 0; Parameters: "--no-browser"; Tasks: autostart

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--lan"; Description: "Launch {#MyAppName} (LAN mode)"; Flags: nowait postinstall skipifsilent; Tasks: lanaccess
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent; Tasks: not lanaccess

[Code]
const
  FirewallRuleName = 'Dr Oryx Host (LAN)';
  DefaultPort = '8899';

procedure AddFirewallRule;
var
  Args, ExePath: String;
  ResultCode: Integer;
begin
  ExePath := ExpandConstant('{app}\app-server.exe');
  Exec('netsh.exe', 'advfirewall firewall delete rule name="' + FirewallRuleName + '"',
    '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Args := 'advfirewall firewall add rule name="' + FirewallRuleName +
    '" dir=in action=allow protocol=TCP localport=' + DefaultPort +
    ' profile=private program="' + ExePath + '" enable=yes';
  if (not Exec('netsh.exe', Args, '', SW_HIDE, ewWaitUntilTerminated, ResultCode)) or (ResultCode <> 0) then
    MsgBox('Setup could not add the Windows Firewall rule. Other computers may not be able to connect until you allow '
      + ExePath + ' on TCP port ' + DefaultPort + ' (Private networks) in Windows Defender Firewall.',
      mbError, MB_OK);
end;

procedure RemoveFirewallRule;
var
  ResultCode: Integer;
begin
  Exec('netsh.exe', 'advfirewall firewall delete rule name="' + FirewallRuleName + '"',
    '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('lanaccess') then
    AddFirewallRule;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RemoveFirewallRule;
end;
