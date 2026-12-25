[Setup]
AppId={{2A586892-E0AA-4288-BC1F-207A3BE9AF3B}
AppName=VuNMix Desktop (Rust)
AppVersion=0.6.1
AppPublisher=VuNL
DefaultDirName={localappdata}\Programs\VuNMix-Rust
DefaultGroupName=VuNMix Desktop (Rust)
OutputDir=dist
OutputBaseFilename=VuNMix-Windows-Setup-0.6.1
SetupIconFile=..\desktop\assets\icon.ico
UninstallDisplayIcon={app}\VuNMix.exe
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
AppMutex=Local\VuNMixDesktopSingleton,Local\VuNMixFlash
CloseApplications=no
RestartApplications=no
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "bundle\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\VuNMix Desktop (Rust)"; Filename: "{app}\VuNMix.exe"
Name: "{autodesktop}\VuNMix Desktop (Rust)"; Filename: "{app}\VuNMix.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\VuNMix.exe"; Description: "Launch VuNMix"; Flags: nowait postinstall skipifsilent

Filename: "{app}\VuNMix.exe"; Flags: nowait runasoriginaluser skipifnotsilent; Check: ShouldLaunch

[Code]
function ShouldLaunch(): Boolean;
begin
  Result := ExpandConstant('{param:LAUNCH|1}') <> '0';
end;

function InitializeSetup(): Boolean;
var
  Waits: Integer;
begin
  Result := False;
  { The old updater creates Setup before its GUI and serial workers exit. }
  for Waits := 1 to 180 do begin
    if CheckForMutexes('Local\VuNMixFlash') then begin
      SuppressibleMsgBox('Finish the firmware update before installing.', mbError, MB_OK, IDOK);
      Exit;
    end;
    if not CheckForMutexes('Local\VuNMixDesktopSingleton') then begin
      Result := True;
      Exit;
    end;
    if (Waits = 12) and not WizardSilent then
      if MsgBox('Exit VuNMix from the system tray before continuing.', mbConfirmation, MB_OKCANCEL) = IDCANCEL then Exit;
    Sleep(250);
  end;
  SuppressibleMsgBox('VuNMix is still running. Exit from the tray, then retry.', mbError, MB_OK, IDOK);
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Cmd, RunKey: String;
begin
  if Step <> ssPostInstall then Exit;
  RunKey := 'Software\Microsoft\Windows\CurrentVersion\Run';
  if RegQueryStringValue(HKCU, RunKey, 'VuNMix', Cmd) then
    if Pos('\vunmix.exe"', Lowercase(Cmd)) > 0 then
      RegWriteStringValue(HKCU, RunKey, 'VuNMix', ExpandConstant('"{app}\VuNMix.exe" --tray'));
end;

function InitializeUninstall(): Boolean;
begin
  Result := not CheckForMutexes('Local\VuNMixFlash');
  if not Result then
    MsgBox('Finish the firmware update first.', mbError, MB_OK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Cmd: string;
begin
  if CurUninstallStep = usUninstall then
    if RegQueryStringValue(HKCU,'Software\Microsoft\Windows\CurrentVersion\Run','VuNMix',Cmd) then
      if Pos(ExpandConstant('{app}\VuNMix.exe'), Cmd) > 0 then
        RegDeleteValue(HKCU,'Software\Microsoft\Windows\CurrentVersion\Run','VuNMix');
end;
