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
; Cua so Timbre chi an xuong khay khi bam X nen Restart Manager khong dong duoc app: tu cho o InitializeSetup.
CloseApplications=no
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
; Cap nhat im lang (tu Timbre): mo lai app sau khi cai xong. Cai co giao dien thi dung muc o tren.
Filename: "{app}\timbre.exe"; Flags: nowait skipifnotsilent

[UninstallDelete]
; Loi tat "Khoi dong cung Windows" do app tu tao (crates/platform/src/autostart).
Type: files; Name: "{userstartup}\Timbre.lnk"

[Code]
const
  MutexName = 'Local\Timbre.SingleInstance';
  WaitMs = 20000;

function TimbreRunning(): Boolean;
begin
  Result := CheckForMutexes(MutexName);
end;

{ Cap nhat tu Timbre: app vua duoc yeu cau thoat, doi toi 20 s cho no tha mutex roi moi ghi de.
  Het gio ma van chay thi dung han (khong cai de nua voi). Cai co giao dien thi hoi ngay. }
function InitializeSetup(): Boolean;
var
  Waited: Integer;
begin
  Result := True;
  if WizardSilent then
  begin
    Waited := 0;
    while TimbreRunning() and (Waited < WaitMs) do
    begin
      Sleep(200);
      Waited := Waited + 200;
    end;
    if TimbreRunning() then
      Result := False;
  end
  else
  begin
    while TimbreRunning() do
    begin
      if MsgBox('Timbre is still running. Quit it from the tray icon (right-click > Quit), then click Retry.',
        mbInformation, MB_RETRYCANCEL) = IDCANCEL then
      begin
        Result := False;
        Exit;
      end;
    end;
  end;
end;

{ Go cai dat cung phai cho Timbre thoat, neu khong exe dang chay se bi bo lai. }
function InitializeUninstall(): Boolean;
begin
  Result := True;
  if UninstallSilent then
  begin
    Result := not TimbreRunning();
    exit;
  end;
  while TimbreRunning() do
  begin
    if MsgBox('Timbre is still running. Quit it from the tray icon (right-click > Quit), then click Retry.',
      mbInformation, MB_RETRYCANCEL) = IDCANCEL then
    begin
      Result := False;
      Exit;
    end;
  end;
end;
