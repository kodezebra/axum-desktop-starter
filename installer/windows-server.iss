; Dr Oryx server installer (machine-wide host install, admin required so
; Setup can add the firewall rule and write the per-user config). The server
; is one exe with the UI embedded; all data lives in the OS app-data dir and
; is kept on uninstall/upgrade. Accepting the default tasks makes the host
; reachable from a browser on the private network with no manual steps:
; a Private-profile firewall rule for this exe plus "lan": true in
; config.json, and a Start-with-Windows shortcut. Clones: rename product,
; regenerate AppId GUID, and update the [Code] constants below
; (scripts/clone_app.py rewrites DataOrg/DataApp/DefaultPort).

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
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon
Name: "{userstartup}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Parameters: "--no-browser"; Tasks: autostart

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--lan"; Description: "Launch {#MyAppName} (LAN mode)"; Flags: nowait postinstall skipifsilent; Tasks: lanaccess
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent; Tasks: not lanaccess

[Code]
const
  FirewallRuleName = 'Dr Oryx Host (LAN)';
  DataOrg = 'example';
  DataApp = 'droryx';
  DefaultPort = '8899';

function LanConfigPath: String;
begin
  Result := ExpandConstant('{userappdata}\') + DataOrg + '\' + DataApp + '\config.json';
end;

procedure SeedLanConfig;
var
  FilePath, Content: String;
  Raw: AnsiString;
begin
  FilePath := LanConfigPath;
  ForceDirectories(ExtractFilePath(FilePath));
  if FileExists(FilePath) then begin
    if LoadStringFromFile(FilePath, Raw) then begin
      Content := String(Raw);
      if Pos('"lan": true', Content) = 0 then begin
        if Pos('"lan": false', Content) > 0 then
          StringChangeEx(Content, '"lan": false', '"lan": true', True)
        else if Pos('"lan"', Content) = 0 then
          StringChangeEx(Content, '{', '{' + #13#10 + '  "lan": true,', False);
        SaveStringToFile(FilePath, AnsiString(Content), False);
      end;
    end;
  end else begin
    Content := '{' + #13#10 + '  "port": ' + DefaultPort + ',' + #13#10 +
      '  "lan": true,' + #13#10 + '  "log_level": "info"' + #13#10 + '}' + #13#10;
    SaveStringToFile(FilePath, AnsiString(Content), False);
  end;
end;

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
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('lanaccess') then begin
    SeedLanConfig;
    AddFirewallRule;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RemoveFirewallRule;
end;
