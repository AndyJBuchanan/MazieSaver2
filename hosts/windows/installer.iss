; Inno Setup (6.3 or later) script for the Windows installer, compiled by the
; "Windows build" workflow, which passes:
;   /DAppVersion=<x.y.z>   from Cargo.toml (scripts/version.sh)
;   /DAppBuild=<n>         the build number
;   /DSourceDir=<path>     holds MazieSaver2.scr and LICENSE
;   /DOutputDir=<path>     where the setup program goes

#ifndef AppVersion
  #error AppVersion must be defined
#endif
#ifndef AppBuild
  #error AppBuild must be defined
#endif
#ifndef SourceDir
  #error SourceDir must be defined
#endif
#ifndef OutputDir
  #error OutputDir must be defined
#endif

#define AppName "MazieSaver2"
#define Saver "MazieSaver2.scr"

[Setup]
; Never change AppId: Windows uses it to recognise upgrades and the uninstaller entry.
AppId={{67B4AC40-9FD5-4BF3-A36A-1561FAB2EE56}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Andy Buchanan
VersionInfoVersion={#AppVersion}.{#AppBuild}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} setup
; The screen saver goes into System32, so administrator rights are needed.
PrivilegesRequired=admin
DefaultDirName={autopf}\{#AppName}
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
UninstallDisplayName={#AppName}
UninstallDisplayIcon={sys}\{#Saver}
OutputDir={#OutputDir}
OutputBaseFilename={#AppName}-{#AppVersion}-Windows-x64-Setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes
; Screen Saver Settings runs the saver for its little picture, and a running one cannot
; be replaced. Setup looks only for programs using .exe, .dll and .chm files unless told
; otherwise. It asks before closing them. Forced, as the saver has no window of its own
; there to be asked to close, and nothing to lose.
CloseApplications=force
CloseApplicationsFilter=*.scr
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
WelcomeLabel1=Welcome to the [name/ver] Setup Wizard
WelcomeLabel2=This will install the [name/ver] screen saver (build {#AppBuild}) for everyone who uses this PC.

[Files]
Source: "{#SourceDir}\{#Saver}"; DestDir: "{sys}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Run]
; Windows' own "Install" action for a .scr: opens Screen Saver Settings with it chosen.
Filename: "{sys}\rundll32.exe"; Parameters: "desk.cpl,InstallScreenSaver {sys}\{#Saver}"; Description: "Open Screen Saver Settings with {#AppName} selected"; Flags: nowait postinstall skipifsilent

[Code]
const
  DesktopKey = 'Control Panel\Desktop';
  ChosenValue = 'SCRNSAVE.EXE';

{ Windows gives a running saver half a minute to close by itself, which it never does.
  So end it at once, unless the user chose not to have it closed. }
procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if (CurStep = ssInstall) and not WizardForm.PreparingNoRadio.Checked then
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#Saver}', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

{ If ours is the chosen screen saver of the user uninstalling, unchoose it. Windows
  may have stored the short (8.3) name, so this runs while the file is still there. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Chosen, Name: String;
begin
  if CurUninstallStep <> usUninstall then
    exit;
  if not RegQueryStringValue(HKCU, DesktopKey, ChosenValue, Chosen) then
    exit;
  Name := ExtractFileName(Chosen);
  if (CompareText(Name, '{#Saver}') = 0) or
     (CompareText(Name, ExtractFileName(GetShortName(ExpandConstant('{sys}\{#Saver}')))) = 0) then
    RegDeleteValue(HKCU, DesktopKey, ChosenValue);
end;
