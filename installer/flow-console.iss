; Installer for Windows, made with Inno Setup 6:
;   cargo build --release
;   ISCC installer\flow-console.iss

#ifndef Exe
  #define Exe "..\target\release\flow-console.exe"
#endif
; The demo mode has names of its own, for trying the installer out.
#ifndef Mutex
  #define Mutex "Flow8Controller"
  #define Tray "Flow8ControllerTray"
#endif
#define Name "FLOW Console"
#define Version GetStringFileInfo(Exe, "ProductVersion")
#define Url "https://github.com/dannyrush/flow-console"

[Setup]
AppId={{5B0B7E0C-6E0B-4E53-9D0C-2F1B6A8C7F41}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=Damian Zbroiński (dannyrush)
AppPublisherURL={#Url}
AppSupportURL={#Url}
AppUpdatesURL={#Url}/releases
VersionInfoVersion={#Version}
; Asks: only for me (no administrator needed) or for all users, in Program Files.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
; The program itself keeps its settings per user in both cases.
UsedUserAreasWarning=no
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\target\installer
OutputBaseFilename=FLOW-Console-Setup-{#Version}
SetupIconFile=..\resources\icon.ico
UninstallDisplayIcon={app}\{#Name}.exe
UninstallDisplayName={#Name}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; The program is closed below; Windows would only hide it to the tray.
CloseApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"

[CustomMessages]
en.StillRunning=FLOW Console is still running. Close it (right-click its icon next to the clock, Exit) and try again.
pl.StillRunning=FLOW Console nadal działa. Zamknij program (prawy przycisk na ikonie obok zegara, Exit) i spróbuj ponownie.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "{#Name}.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Name}.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Name}.exe"; Tasks: desktopicon

[Registry]
; Written by the program when "Start with Windows" is on.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#Name}"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\{#Name}.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[Code]
{ Asks a running copy to end, as Exit in its tray menu does. }
function ProgramClosed(): Boolean;
var
  Tray: HWND;
  I: Integer;
begin
  if CheckForMutexes('{#Mutex}') then
  begin
    Tray := FindWindowByClassName('{#Tray}');
    if Tray <> 0 then
      PostMessage(Tray, $0111, 2, 0);
    for I := 1 to 50 do
      if CheckForMutexes('{#Mutex}') then
        Sleep(100);
  end;
  Result := not CheckForMutexes('{#Mutex}');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not ProgramClosed() then
    Result := CustomMessage('StillRunning');
end;

function InitializeUninstall(): Boolean;
begin
  Result := ProgramClosed();
  if not Result then
    SuppressibleMsgBox(CustomMessage('StillRunning'), mbError, MB_OK, IDOK);
end;
