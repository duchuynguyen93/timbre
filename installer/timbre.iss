#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
; AppId cố định: bản cài sau ghi đè bản trước. Không đổi GUID này.
AppId={{B7A3C5E2-4F1D-4E8A-9C26-5D0E7A1B93F4}
AppName=Timbre
AppVersion={#AppVersion}
AppPublisher=duchuynguyen93
DefaultDirName={autopf}\Timbre
DefaultGroupName=Timbre
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\timbre.exe
SetupIconFile=..\crates\app\assets\icon\timbre.ico
OutputDir=..\dist
OutputBaseFilename=Timbre-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Trang cuối nhắc cài VB-Audio Virtual Cable (không đóng gói kèm).
InfoAfterFile=cable-note.txt

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\timbre.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Timbre"; Filename: "{app}\timbre.exe"
Name: "{autodesktop}\Timbre"; Filename: "{app}\timbre.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\timbre.exe"; Description: "{cm:LaunchProgram,Timbre}"; Flags: nowait postinstall skipifsilent
