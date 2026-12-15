; Inno Setup script for the Dili Schedule installer.
; Built in CI: iscc /DAppVersion=0.1.0 installer\dili-schedule.iss
; Installs per-user (no admin prompt) into %LOCALAPPDATA%\Programs\Dili Schedule.
; Uninstalling keeps the user's schedule and settings in %APPDATA%\Dili Schedule,
; but removes the app's registry entries (start with Windows, notification identity).

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

#define AppName "Dili Schedule"
#define AppExe "Dili Schedule.exe"
#define AppUrl "https://github.com/MandiliCode/dili-schedule"

[Setup]
; Never change AppId: Windows uses it to recognise updates of the same app.
AppId={{6D3C2A8E-4B7F-4E21-9C55-0F8B1D2A7E64}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=MandiliCode
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}/issues
AppUpdatesURL={#AppUrl}/releases
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
LicenseFile=..\LICENSE
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
OutputDir=..\dist
OutputBaseFilename=DiliSchedule-{#AppVersion}-Setup-x64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
; The app keeps running in the tray; setup asks to quit it first (the app holds this mutex).
AppMutex=MandiliCode.DiliSchedule.Running

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\dili-schedule.exe"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion

[Icons]
; The AppUserModelID lets Windows show the app's own name and icon on notifications (v0.2).
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "MandiliCode.DiliSchedule"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "MandiliCode.DiliSchedule"; Tasks: desktopicon

[Registry]
; The app writes these itself (start with Windows, notification name and icon).
; They're removed on uninstall; installing or updating leaves them alone.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Dili Schedule"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\MandiliCode.DiliSchedule"; ValueType: none; Flags: uninsdeletekey dontcreatekey

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
