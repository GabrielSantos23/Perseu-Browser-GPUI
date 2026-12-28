; The Windows installer, built by .github/workflows/release.yml with
; `iscc /DVersion=x.y.z installer/perseus.iss`. Installs for the current user
; only, in a folder the user can write, so the updater (shell/src/updates.rs)
; can copy new versions over it without asking for admin rights.
#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{8C3F4E7A-5B21-4D7E-9A61-PERSEUS0001}
AppName=Perseus
AppVersion={#Version}
AppPublisher=Perseus
DefaultDirName={localappdata}\Programs\Perseus
DefaultGroupName=Perseus
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..
OutputBaseFilename=Perseus-{#Version}-windows-x64-setup
SetupIconFile=..\shell\assets\perseus.ico
UninstallDisplayIcon={app}\perseus.exe
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Files]
Source: "..\target\release-bundle\Perseus\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\Perseus"; Filename: "{app}\perseus.exe"
Name: "{userdesktop}\Perseus"; Filename: "{app}\perseus.exe"; Tasks: desktopicon

; What Perseus tells Windows to show its notifications as its own (shell/src/zgx_host/notes.rs).
[Registry]
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\Perseus.Browser"; Flags: dontcreatekey uninsdeletekey

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\perseus.exe"; Description: "Launch Perseus"; Flags: nowait postinstall skipifsilent
