; The installer of FreeInk for Windows, made with Inno Setup 6:
;   iscc /DVersion=1.2.0 /DProgram=<freeink-app.exe> windows.iss
; It installs for one user: without administrator rights the app can still update itself, and the
; print window of Windows accepts it.
; The file name must not contain "rust-windows": the app replaces itself with such a file.

[Setup]
AppId=org.freeink.native
AppName=FreeInk
AppVersion={#Version}
AppPublisher=FreeInk
AppPublisherURL=https://huythedev.com/freeink/
AppSupportURL=https://github.com/huythedev/freeink/issues
VersionInfoVersion={#Version}
; Where the old Electron app puts this one too, so that there is only one.
DefaultDirName={localappdata}\FreeInk Native
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
MinVersion=10.0
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ShowLanguageDialog=auto
WizardStyle=modern
SetupIconFile=..\..\assets\app.ico
UninstallDisplayName=FreeInk
UninstallDisplayIcon={app}\FreeInk.exe
ChangesAssociations=yes
CloseApplications=no
OutputDir=..\dist
OutputBaseFilename=FreeInk-{#Version}-setup

[Languages]
Name: en; MessagesFile: compiler:Default.isl
Name: vi; MessagesFile: Vietnamese.isl

[CustomMessages]
en.OldNotes=This computer has notes from an older FreeInk. This installer does not copy them.%n%nOpen the instructions for moving them first?%n%nYes: stop here and open the instructions.%nNo: install now. The old notes stay where they are.
vi.OldNotes=Máy này có ghi chú của bản FreeInk cũ. Bộ cài này không tự chép chúng sang.%n%nMở hướng dẫn chuyển ghi chú trước?%n%nCó: dừng ở đây và mở hướng dẫn.%nKhông: cài luôn. Ghi chú cũ vẫn nằm nguyên chỗ cũ.

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "{#Program}"; DestDir: "{app}"; DestName: FreeInk.exe; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\FreeInk"; Filename: "{app}\FreeInk.exe"
Name: "{autodesktop}\FreeInk"; Filename: "{app}\FreeInk.exe"; Tasks: desktopicon

[Registry]
; The app writes these when it starts, too, for those who did not install it.
Root: HKCU; Subkey: "Software\Classes\FreeInk.Native"; Flags: dontcreatekey uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "FreeInk.Native"; ValueData: ""; Flags: uninsdeletevalue

[Run]
Filename: "{app}\FreeInk.exe"; Description: "{cm:LaunchProgram,FreeInk}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\FreeInk.exe.bak"

[Code]
{ Notes that the old app has not copied to this one yet. Its Updates button does that. }
function OldNotesWait: Boolean;
var
  State: AnsiString;
begin
  Result := DirExists(ExpandConstant('{userappdata}\FreeInk\IndexedDB'));
  if Result and LoadStringFromFile(ExpandConstant('{userappdata}\FreeInk\native-app.json'), State) then
    Result := Pos('"moved"', State) = 0;
end;

function InitializeSetup: Boolean;
var
  Answer, Code: Integer;
begin
  Result := True;
  if OldNotesWait then
  begin
    Answer := SuppressibleMsgBox(CustomMessage('OldNotes'), mbConfirmation, MB_YESNOCANCEL, IDCANCEL);
    if Answer = IDYES then
      ShellExec('open', 'https://huythedev.com/freeink/upgrade.html?lang=' + ActiveLanguage, '', '', SW_SHOWNORMAL, ewNoWait, Code);
    Result := Answer = IDNO;
  end;
end;

{ Asks an open FreeInk to close and waits, because it saves first. }
procedure CloseFreeInk;
var
  Tries, Code: Integer;
begin
  for Tries := 1 to 20 do
  begin
    if not Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM FreeInk.exe', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
      Break;
    Sleep(500);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseFreeInk;
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    CloseFreeInk;
end;
