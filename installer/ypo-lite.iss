; Ypo-Lite installer. Built by scripts\release.ps1, which passes
; /DAppVersion=<workspace version> and signs the executables beforehand.
;
; Per-user only (no elevation): the apps register themselves in HKCU\...\Run,
; and the default configuration belongs in the installing user's profile, so a
; machine-wide install would gain nothing.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define Target "..\target\release"
; A file version is numbers only: "0.6.0-rc2" gives "0.6.0".
#if Pos("-", AppVersion) > 0
  #define NumericVersion Copy(AppVersion, 1, Pos("-", AppVersion) - 1)
#else
  #define NumericVersion AppVersion
#endif

; The settings apps need this runtime, and windows-reactor 0.101 asks for at
; least 2.6.4. Newer releases are at https://aka.ms/windowsappsdk; updating this
; means updating the checksum too. Raise RuntimeMinimum with windows-reactor.
#define RuntimeMinimum "2.6.4.0"
#define RuntimeFile "windowsappruntimeinstall-x64.exe"
#define RuntimeUrl "https://aka.ms/windowsappsdk/2.6/2.6.4/" + RuntimeFile
#define RuntimeSha256 "9bf9c28bfa745a5d3c88b3da29b5c7bec0dc88b42fafa3f918ef0b85ea9bba33"

; What Y-View is offered for in "Open with": apps/y-view/src/formats.rs, less .cur.
#define ViewProgId "YpoLite.YView.Image"
#define ViewCapabilities "Software\Ypo-Lite\Y-View\Capabilities"
#dim ViewTypes[21] {"jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "dib", "tif", "tiff", "ico", "jxr", "wdp", "dds", "webp", "heic", "heif", "hif", "avif", "jxl", "dng"}
#define ViewType 0

[Setup]
AppId={{B3C1F0E2-6D4A-4E0B-9A57-0C4E7A1D2F68}
AppName=Ypo-Lite
AppVersion={#AppVersion}
AppPublisher=Ypo-Lite
AppPublisherURL=https://github.com/ypo-lite
AppSupportURL=https://github.com/ypo-lite/ypo-lite/issues
AppUpdatesURL=https://github.com/ypo-lite/ypo-lite/releases
; The version in the setup file's own properties.
VersionInfoVersion={#NumericVersion}
VersionInfoProductTextVersion={#AppVersion}
; Windows 10 1809, the oldest the Windows App Runtime supports.
MinVersion=10.0.17763
DefaultDirName={autopf}\Ypo-Lite
DefaultGroupName=Ypo-Lite
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=ypo-lite-setup-{#AppVersion}
Compression=lzma2/ultra
SolidCompression=yes
; Explorer is told that the "Open with" entries changed.
ChangesAssociations=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
UninstallDisplayName=Ypo-Lite
; The suite's icon, on the setup and (through it) the uninstaller.
SetupIconFile=ypo-lite.ico
; The same look on the wizard's pages, at 100% and 200%.
WizardImageFile=wizard-164.bmp,wizard-328.bmp
WizardSmallImageFile=wizard-small-55.bmp,wizard-small-110.bmp
; Tray apps keep their exe locked: close them before replacing files. [Code]
; starts them again: the apps do not register for the Restart Manager's restart.
CloseApplications=force
RestartApplications=no
; Signs the setup and uninstaller when release.ps1 defines the `signtool` command.
#ifdef Sign
SignTool=signtool
SignedUninstaller=yes
#endif

[Components]
Name: "snap"; Description: "Y-Snap (window management)"; Types: full custom; Flags: checkablealone
Name: "snap\config"; Description: "Y-Snap settings"; Types: full custom
Name: "pop"; Description: "Y-Pop"; Types: full custom; Flags: checkablealone
Name: "pop\config"; Description: "Y-Pop settings"; Types: full custom
Name: "coustic"; Description: "Y-Coustic (audio)"; Types: full custom; Flags: checkablealone
Name: "coustic\config"; Description: "Y-Coustic settings"; Types: full custom
Name: "plore"; Description: "Y-Plore (file explorer)"; Types: full custom; Flags: checkablealone
Name: "plore\config"; Description: "Y-Plore settings"; Types: full custom
Name: "dit"; Description: "Y-Dit (text editor)"; Types: full custom; Flags: checkablealone
Name: "dit\config"; Description: "Y-Dit settings"; Types: full custom
Name: "view"; Description: "Y-View (image viewer)"; Types: full custom; Flags: checkablealone
Name: "view\config"; Description: "Y-View settings"; Types: full custom

[Tasks]
; The apps also have their own "Start with Windows" menu item.
Name: "snapstartup"; Description: "Start Y-Snap with Windows"; Components: snap; Flags: unchecked

; What is no longer ticked goes. The configurations stay: they are the user's.
[InstallDelete]
Type: files; Name: "{app}\y-snap.exe"; Components: not snap
Type: files; Name: "{group}\Y-Snap.lnk"; Components: not snap
Type: files; Name: "{app}\y-snap-config.exe"; Components: not snap\config
Type: files; Name: "{group}\Y-Snap settings.lnk"; Components: not snap\config
Type: files; Name: "{app}\y-pop.exe"; Components: not pop
Type: files; Name: "{group}\Y-Pop.lnk"; Components: not pop
Type: files; Name: "{app}\y-pop-config.exe"; Components: not pop\config
Type: files; Name: "{group}\Y-Pop settings.lnk"; Components: not pop\config
Type: files; Name: "{app}\y-coustic.exe"; Components: not coustic
Type: files; Name: "{group}\Y-Coustic.lnk"; Components: not coustic
Type: files; Name: "{app}\y-coustic-config.exe"; Components: not coustic\config
Type: files; Name: "{group}\Y-Coustic settings.lnk"; Components: not coustic\config
Type: files; Name: "{app}\y-plore.exe"; Components: not plore
Type: files; Name: "{group}\Y-Plore.lnk"; Components: not plore
Type: files; Name: "{app}\y-plore-config.exe"; Components: not plore\config
Type: files; Name: "{group}\Y-Plore settings.lnk"; Components: not plore\config
Type: files; Name: "{app}\y-dit.exe"; Components: not dit
Type: files; Name: "{group}\Y-Dit.lnk"; Components: not dit
Type: files; Name: "{app}\y-dit-config.exe"; Components: not dit\config
Type: files; Name: "{group}\Y-Dit settings.lnk"; Components: not dit\config
Type: files; Name: "{app}\y-view.exe"; Components: not view
Type: files; Name: "{group}\Y-View.lnk"; Components: not view
Type: files; Name: "{app}\y-view-config.exe"; Components: not view\config
Type: files; Name: "{group}\Y-View settings.lnk"; Components: not view\config

[Files]
Source: "{#Target}\y-snap.exe"; DestDir: "{app}"; Components: snap; Flags: ignoreversion
Source: "{#Target}\y-snap-config.exe"; DestDir: "{app}"; Components: snap\config; Flags: ignoreversion
Source: "{#Target}\y-pop.exe"; DestDir: "{app}"; Components: pop; Flags: ignoreversion
Source: "{#Target}\y-pop-config.exe"; DestDir: "{app}"; Components: pop\config; Flags: ignoreversion
Source: "{#Target}\y-coustic.exe"; DestDir: "{app}"; Components: coustic; Flags: ignoreversion
Source: "{#Target}\y-coustic-config.exe"; DestDir: "{app}"; Components: coustic\config; Flags: ignoreversion
Source: "{#Target}\y-plore.exe"; DestDir: "{app}"; Components: plore; Flags: ignoreversion
Source: "{#Target}\y-plore-config.exe"; DestDir: "{app}"; Components: plore\config; Flags: ignoreversion
Source: "{#Target}\y-dit.exe"; DestDir: "{app}"; Components: dit; Flags: ignoreversion
Source: "{#Target}\y-dit-config.exe"; DestDir: "{app}"; Components: dit\config; Flags: ignoreversion
Source: "{#Target}\y-view.exe"; DestDir: "{app}"; Components: view; Flags: ignoreversion
Source: "{#Target}\y-view-config.exe"; DestDir: "{app}"; Components: view\config; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
; Y-Snap does nothing without a configuration, and Y-Pop has an empty menu.
; An existing file is the user's own: never replace it, never remove it.
Source: "..\apps\y-snap\rsc\y-snap.xml"; DestDir: "{userappdata}\Ypo-Lite"; Components: snap; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\apps\y-pop\rsc\y-pop.xml"; DestDir: "{userappdata}\Ypo-Lite"; Components: pop; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\apps\y-coustic\rsc\y-coustic.xml"; DestDir: "{userappdata}\Ypo-Lite"; Components: coustic; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\apps\y-plore\rsc\y-plore.xml"; DestDir: "{userappdata}\Ypo-Lite"; Components: plore; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\apps\y-dit\rsc\y-dit.xml"; DestDir: "{userappdata}\Ypo-Lite"; Components: dit; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\apps\y-view\rsc\y-view.xml"; DestDir: "{userappdata}\Ypo-Lite"; Components: view; Flags: onlyifdoesntexist uninsneveruninstall

[Icons]
Name: "{group}\Y-Snap"; Filename: "{app}\y-snap.exe"; Components: snap
Name: "{group}\Y-Snap settings"; Filename: "{app}\y-snap-config.exe"; Components: snap\config
Name: "{group}\Y-Pop"; Filename: "{app}\y-pop.exe"; Components: pop
Name: "{group}\Y-Pop settings"; Filename: "{app}\y-pop-config.exe"; Components: pop\config
Name: "{group}\Y-Coustic"; Filename: "{app}\y-coustic.exe"; Components: coustic
Name: "{group}\Y-Coustic settings"; Filename: "{app}\y-coustic-config.exe"; Components: coustic\config
Name: "{group}\Y-Plore"; Filename: "{app}\y-plore.exe"; Components: plore
Name: "{group}\Y-Plore settings"; Filename: "{app}\y-plore-config.exe"; Components: plore\config
Name: "{group}\Y-Dit"; Filename: "{app}\y-dit.exe"; Components: dit
Name: "{group}\Y-Dit settings"; Filename: "{app}\y-dit-config.exe"; Components: dit\config
Name: "{group}\Y-View"; Filename: "{app}\y-view.exe"; Components: view
Name: "{group}\Y-View settings"; Filename: "{app}\y-view-config.exe"; Components: view\config

[Run]
; Not offered when Setup runs elevated ("Run as administrator"): the apps would
; inherit the administrator rights. Nor is an app that [Code] has restarted.
Filename: "{app}\y-snap.exe"; Description: "Start Y-Snap"; Components: snap; Check: OfferLaunch('y-snap.exe'); Flags: nowait postinstall skipifsilent
Filename: "{app}\y-pop.exe"; Description: "Start Y-Pop"; Components: pop; Check: OfferLaunch('y-pop.exe'); Flags: nowait postinstall skipifsilent unchecked
Filename: "{app}\y-coustic.exe"; Description: "Start Y-Coustic"; Components: coustic; Check: OfferLaunch('y-coustic.exe'); Flags: nowait postinstall skipifsilent unchecked
Filename: "{app}\y-plore.exe"; Description: "Start Y-Plore"; Components: plore; Check: OfferLaunch('y-plore.exe'); Flags: nowait postinstall skipifsilent unchecked
Filename: "{app}\y-dit.exe"; Description: "Start Y-Dit"; Components: dit; Check: OfferLaunch('y-dit.exe'); Flags: nowait postinstall skipifsilent unchecked
Filename: "{app}\y-view.exe"; Description: "Start Y-View"; Components: view; Check: OfferLaunch('y-view.exe'); Flags: nowait postinstall skipifsilent unchecked

[UninstallRun]
; Stop the apps so their files can be deleted.
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-snap.exe"; Flags: runhidden; RunOnceId: "KillSnap"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-pop.exe"; Flags: runhidden; RunOnceId: "KillPop"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-coustic.exe"; Flags: runhidden; RunOnceId: "KillCoustic"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-plore.exe"; Flags: runhidden; RunOnceId: "KillPlore"
; Unsaved text is not lost: Y-Dit keeps a backup as it is typed.
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-dit.exe"; Flags: runhidden; RunOnceId: "KillDit"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-snap-config.exe"; Flags: runhidden; RunOnceId: "KillSnapConfig"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-pop-config.exe"; Flags: runhidden; RunOnceId: "KillPopConfig"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-coustic-config.exe"; Flags: runhidden; RunOnceId: "KillCousticConfig"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-plore-config.exe"; Flags: runhidden; RunOnceId: "KillPloreConfig"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-dit-config.exe"; Flags: runhidden; RunOnceId: "KillDitConfig"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-view.exe"; Flags: runhidden; RunOnceId: "KillView"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM y-view-config.exe"; Flags: runhidden; RunOnceId: "KillViewConfig"

[Registry]
; Written by the "Start Y-Snap with Windows" task, in the form y_core::startup uses.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Y-Snap"; ValueData: """{app}\y-snap.exe"""; Tasks: snapstartup; Flags: uninsdeletevalue
; The apps' own "Start with Windows" writes these values (ipc::STARTUP_NAME); remove
; them on uninstall so the Run key does not keep pointing at a deleted file.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Y-Snap"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Y-Pop"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Y-Coustic"; Flags: dontcreatekey uninsdeletevalue

; Y-View in the "Open with" menu of pictures, and in Windows' Default apps. The
; default viewer of a type stays the user's choice.
Root: HKA; Subkey: "Software\Classes\{#ViewProgId}"; ValueType: string; ValueData: "Picture"; Components: view; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ViewProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\y-view.exe,0"; Components: view
Root: HKA; Subkey: "Software\Classes\{#ViewProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\y-view.exe"" ""%1"""; Components: view
Root: HKA; Subkey: "Software\Classes\Applications\y-view.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Y-View"; Components: view; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\y-view.exe\shell\open\command"; ValueType: string; ValueData: """{app}\y-view.exe"" ""%1"""; Components: view
Root: HKA; Subkey: "{#ViewCapabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Y-View"; Components: view; Flags: uninsdeletekey
Root: HKA; Subkey: "{#ViewCapabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A light image viewer"; Components: view
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Y-View"; ValueData: "{#ViewCapabilities}"; Components: view; Flags: uninsdeletevalue
#sub RegisterViewType
Root: HKA; Subkey: "Software\Classes\.{#ViewTypes[ViewType]}\OpenWithProgids"; ValueType: string; ValueName: "{#ViewProgId}"; ValueData: ""; Components: view; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\y-view.exe\SupportedTypes"; ValueType: string; ValueName: ".{#ViewTypes[ViewType]}"; ValueData: ""; Components: view
Root: HKA; Subkey: "{#ViewCapabilities}\FileAssociations"; ValueType: string; ValueName: ".{#ViewTypes[ViewType]}"; ValueData: "{#ViewProgId}"; Components: view
Root: HKA; Subkey: "Software\Classes\.{#ViewTypes[ViewType]}\OpenWithProgids"; ValueName: "{#ViewProgId}"; ValueType: none; Components: not view; Flags: deletevalue dontcreatekey
#endsub
#for {ViewType = 0; ViewType < DimOf(ViewTypes); ViewType++} RegisterViewType
; Y-View unticked: what an earlier install registered goes.
Root: HKA; Subkey: "Software\Classes\{#ViewProgId}"; ValueType: none; Components: not view; Flags: deletekey dontcreatekey
Root: HKA; Subkey: "Software\Classes\Applications\y-view.exe"; ValueType: none; Components: not view; Flags: deletekey dontcreatekey
Root: HKA; Subkey: "{#ViewCapabilities}"; ValueType: none; Components: not view; Flags: deletekey dontcreatekey
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: none; ValueName: "Y-View"; Components: not view; Flags: deletevalue dontcreatekey

; Settings in %APPDATA%\Ypo-Lite, and Y-Dit's session and backups in
; %LOCALAPPDATA%\Ypo-Lite, are deliberately left behind on uninstall.

[Code]
var
  DownloadPage: TDownloadWizardPage;
  RuntimeDownloaded: Boolean;
  // Which of the MainApp programs ran from {app} before the files were replaced.
  WasRunning: array[0..5] of Boolean;

// What the previous install recorded, comma-separated; empty on a first one.
function Previous(const Name: String): String;
var
  Value: String;
begin
  Value := '';
  // The key is AppId followed by _is1.
  RegQueryStringValue(HKA, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\' +
    '{B3C1F0E2-6D4A-4E0B-9A57-0C4E7A1D2F68}_is1', 'Inno Setup: ' + Name, Value);
  Result := ',' + Value + ',';
end;

function Listed(const List, Name: String): Boolean;
begin
  Result := Pos(',' + Name + ',', List) > 0;
end;

// Up to 0.5.x the settings were components of their own ("snapconfig"): carry
// that choice over to "snap\config". A /COMPONENTS on the command line wins.
procedure MigrateComponents;
var
  Selected, Deselected, App: String;
  I: Integer;
begin
  if ExpandConstant('{param:COMPONENTS|}') <> '' then
    exit;
  Selected := Previous('Selected Components');
  Deselected := Previous('Deselected Components');
  for I := 0 to 4 do
  begin
    case I of
      0: App := 'snap';
      1: App := 'pop';
      2: App := 'coustic';
      3: App := 'plore';
      4: App := 'dit';
    end;
    // Selecting the settings also selects their app.
    if Listed(Selected, App + 'config') then
      WizardSelectComponents(App + '\config')
    else if Listed(Deselected, App + 'config') then
      WizardSelectComponents('!' + App + '\config');
  end;
end;

// A "Start with Windows" entry that points at a program of this install.
procedure RemoveStartup(const ValueName, Exe: String);
var
  Value: String;
begin
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', ValueName, Value)
    and (Pos(Lowercase(ExpandConstant('{app}\') + Exe), Lowercase(Value)) > 0) then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', ValueName);
end;

procedure RemoveUnwantedStartups;
begin
  if not WizardIsComponentSelected('snap') then
    RemoveStartup('Y-Snap', 'y-snap.exe');
  if not WizardIsComponentSelected('pop') then
    RemoveStartup('Y-Pop', 'y-pop.exe');
  if not WizardIsComponentSelected('coustic') then
    RemoveStartup('Y-Coustic', 'y-coustic.exe');
  // Only a task that was ticked and no longer is: an entry made from Y-Snap's
  // own menu stays.
  if Listed(Previous('Selected Tasks'), 'snapstartup') and not WizardIsTaskSelected('snapstartup') then
    RemoveStartup('Y-Snap', 'y-snap.exe');
end;

// The programs that are started again after an upgrade (not the settings apps).
function MainApp(Index: Integer): String;
begin
  case Index of
    0: Result := 'y-snap.exe';
    1: Result := 'y-pop.exe';
    2: Result := 'y-coustic.exe';
    3: Result := 'y-plore.exe';
    4: Result := 'y-dit.exe';
    5: Result := 'y-view.exe';
  end;
end;

// False for an app that this run removes: it is not started again.
function StillSelected(Index: Integer): Boolean;
begin
  case Index of
    0: Result := WizardIsComponentSelected('snap');
    1: Result := WizardIsComponentSelected('pop');
    2: Result := WizardIsComponentSelected('coustic');
    3: Result := WizardIsComponentSelected('plore');
    4: Result := WizardIsComponentSelected('dit');
    5: Result := WizardIsComponentSelected('view');
  end;
end;

// Only the copy installed here counts: a portable one is not ours to restart.
// If WMI cannot answer, the app counts as not running.
function IsRunning(const Name: String): Boolean;
var
  Locator, Service, Processes, Path: Variant;
  Wanted, Found: String;
  I: Integer;
begin
  Result := False;
  Wanted := ExpandConstant('{app}\') + Name;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\cimv2');
    Processes := Service.ExecQuery(
      'SELECT ExecutablePath FROM Win32_Process WHERE Name = ''' + Name + '''');
    for I := 0 to Processes.Count - 1 do
    begin
      Path := Processes.ItemIndex(I).ExecutablePath;
      // Null for a process of another user.
      if not VarIsNull(Path) then
      begin
        Found := Path;
        if CompareText(Found, Wanted) = 0 then
          Result := True;
      end;
    end;
  except
    Log('Could not list processes: ' + GetExceptionMessage);
  end;
end;

// Runs before Setup closes the applications, in silent installs too.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  I: Integer;
begin
  Result := '';
  // Here, while the previous install's record is still the old one.
  RemoveUnwantedStartups;
  for I := 0 to 5 do
    WasRunning[I] := IsRunning(MainApp(I)) and StillSelected(I);
end;

// Elevated, nothing is started: the app would inherit the administrator rights.
// An app still running was not closed, so a second copy is not wanted.
procedure RestartApps;
var
  I, ResultCode: Integer;
begin
  if IsAdmin then
    exit;
  for I := 0 to 5 do
    if WasRunning[I] and not IsRunning(MainApp(I)) then
      if not Exec(ExpandConstant('{app}\') + MainApp(I), '', ExpandConstant('{app}'),
        SW_SHOWNORMAL, ewNoWait, ResultCode) then
        Log('Could not restart ' + MainApp(I) + ': ' + SysErrorMessage(ResultCode));
end;

// The Finished page's "Start ..." boxes.
function OfferLaunch(const Name: String): Boolean;
var
  I: Integer;
begin
  Result := not IsAdmin;
  for I := 0 to 5 do
    if (MainApp(I) = Name) and WasRunning[I] then
      Result := False;
end;

function OnDownloadProgress(const Url, FileName: String; const Progress, ProgressMax: Int64): Boolean;
begin
  Result := True;
end;

procedure InitializeWizard;
begin
  DownloadPage := CreateDownloadPage('Windows App Runtime',
    'Downloading the runtime the settings apps need...', @OnDownloadProgress);
  MigrateComponents;
end;

// Asks the package manager, the same source the settings apps resolve the
// runtime from. If PowerShell cannot answer, the runtime counts as missing:
// running its installer again does no harm.
function RuntimeInstalled: Boolean;
var
  ResultCode: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -Command "if (Get-AppxPackage -Name Microsoft.WindowsAppRuntime.2 | ' +
    'Where-Object { $_.Architecture -eq ''X64'' -and [version]$_.Version -ge [version]''{#RuntimeMinimum}'' }) ' +
    '{ exit 0 } else { exit 1 }"',
    '', SW_HIDE, ewWaitUntilTerminated, ResultCode) and (ResultCode = 0);
end;

function RuntimeNeeded: Boolean;
begin
  Result := (WizardIsComponentSelected('snap\config') or WizardIsComponentSelected('pop\config')
    or WizardIsComponentSelected('coustic\config')
    or WizardIsComponentSelected('plore\config')
    or WizardIsComponentSelected('dit\config')
    or WizardIsComponentSelected('view\config'))
    and not RuntimeInstalled;
end;

// A failed or cancelled download does not stop the install: Y-Snap and Y-Pop
// do not need the runtime, and the settings apps explain what is missing.
// A silent install never downloads 125 MB unasked.
function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID <> wpReady) or WizardSilent or not RuntimeNeeded then
    exit;

  DownloadPage.Clear;
  DownloadPage.Add('{#RuntimeUrl}', '{#RuntimeFile}', '{#RuntimeSha256}');
  DownloadPage.Show;
  try
    try
      DownloadPage.Download;
      RuntimeDownloaded := True;
    except
      if not DownloadPage.AbortedByUser then
        SuppressibleMsgBox('The Windows App Runtime could not be downloaded. ' +
          'The settings apps will offer to get it when they start.' + #13#10#13#10 +
          GetExceptionMessage, mbError, MB_OK, IDOK);
    end;
  finally
    DownloadPage.Hide;
  end;
end;

procedure InstallRuntime;
var
  ResultCode: Integer;
begin
  WizardForm.StatusLabel.Caption := 'Installing the Windows App Runtime...';
  if not Exec(ExpandConstant('{tmp}\{#RuntimeFile}'), '--quiet', '', SW_HIDE,
    ewWaitUntilTerminated, ResultCode) or (ResultCode <> 0) then
    SuppressibleMsgBox(Format('The Windows App Runtime could not be installed (code 0x%x). ' +
      'The settings apps will offer to get it when they start.', [ResultCode]),
      mbError, MB_OK, IDOK);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then
    exit;
  if RuntimeDownloaded then
    InstallRuntime;
  RestartApps;
end;
