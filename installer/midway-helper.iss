; The Windows installer, built with Inno Setup 6 (see README.md, "Building"):
;   ISCC /DAppVersion=0.8.0 /DAppExe=C:\path\to\midway-helper.exe installer\midway-helper.iss
;
; It installs for the current user only, without administrator rights. The app's own
; updater runs it with /SILENT: it closes the copy in use, replaces it and opens the new
; one. Its name must not start with "midway-helper", which is what CloseRunning ends.
;
; To try it beside an installed copy, pass a debug build and /DSuffix=.Debug: it is then
; another app to Windows, and leaves the real one and Dota's folder alone.

#ifndef AppVersion
  #error Pass the version with /DAppVersion=X.Y.Z
#endif
#ifndef AppExe
  #define AppExe "..\target\release\midway-helper.exe"
#endif
#ifndef Suffix
  #define Suffix ""
#endif

[Setup]
; Identifies the app to Windows across versions: never change it.
AppId={{6B0B4B0E-6A0B-4C7C-9C55-2C1D7E0F7A31}{#Suffix}
AppName=Midway Helper{#Suffix}
AppVersion={#AppVersion}
AppVerName=Midway Helper {#AppVersion}
AppPublisher=Midway Helper contributors
AppPublisherURL=https://github.com/htmyname/midway-helper
AppSupportURL=https://github.com/htmyname/midway-helper/issues
AppUpdatesURL=https://github.com/htmyname/midway-helper/releases
VersionInfoVersion={#AppVersion}
VersionInfoProductName=Midway Helper Setup
PrivilegesRequired=lowest
DefaultDirName={autopf}\Midway Helper{#Suffix}
DisableProgramGroupPage=yes
DisableReadyPage=yes
ShowLanguageDialog=no
LicenseFile=..\LICENSE
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\midway-helper.ico
UninstallDisplayIcon={app}\midway-helper.exe
UninstallDisplayName=Midway Helper{#Suffix}
; CloseRunning does this in the app's own way: it hides in the tray when closed.
CloseApplications=no
OutputDir=..\target\installer
OutputBaseFilename=MidwayHelper-Setup-v{#AppVersion}

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.CouldNotClose=Midway Helper is still open. Close it from its icon next to the clock (Exit) and try again.
es.CouldNotClose=Midway Helper sigue abierto. Ciérralo desde su icono junto al reloj (Salir) e inténtalo de nuevo.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "midway-helper.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Midway Helper{#Suffix}"; Filename: "{app}\midway-helper.exe"
Name: "{autodesktop}\Midway Helper{#Suffix}"; Filename: "{app}\midway-helper.exe"; Tasks: desktopicon

[Run]
; Also after a silent update, so the app comes back on its own.
Filename: "{app}\midway-helper.exe"; Description: "{cm:LaunchProgram,Midway Helper}"; Flags: nowait postinstall

#if Suffix == ""
[UninstallRun]
; Takes the app's Game State Integration file out of Dota's folder.
Filename: "{app}\midway-helper.exe"; Parameters: "--remove-gsi-config"; Flags: runhidden; RunOnceId: "RemoveGsiConfig"
#endif

[Code]
const
  { Held by the app while it runs; see src/instance.rs. }
  RunningMutex = 'MidwayHelper.SingleInstance{#Suffix}';

function WaitUntilClosed(Tenths: Integer): Boolean;
begin
  while CheckForMutexes(RunningMutex) and (Tenths > 0) do begin
    Sleep(100);
    Tenths := Tenths - 1;
  end;
  Result := not CheckForMutexes(RunningMutex);
end;

{ Asks the running copy to exit, wherever it was started from, as a newer copy does.
  Versions before 0.6.6 do not know the message, so what is left is ended. }
function CloseRunning(): Boolean;
var
  Code: Integer;
begin
  Result := not CheckForMutexes(RunningMutex);
  if Result then
    Exit;
  PostBroadcastMessage(RegisterWindowMessage('MidwayHelper.Quit{#Suffix}'), 0, 0);
  Result := WaitUntilClosed(50);
#if Suffix == ""
  if not Result then begin
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /FI "IMAGENAME eq midway-helper*"', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Result := WaitUntilClosed(50);
  end;
#endif
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if CloseRunning() then
    Result := ''
  else
    Result := CustomMessage('CouldNotClose');
end;

function InitializeUninstall(): Boolean;
begin
  Result := CloseRunning();
  if not Result then
    MsgBox(CustomMessage('CouldNotClose'), mbError, MB_OK);
end;
