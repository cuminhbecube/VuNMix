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

[Code]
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
