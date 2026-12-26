; The installer of FreeInk for Windows, made with Inno Setup 6:
;   iscc /DVersion=1.2.0 /DProgram=<freeink-app.exe> windows.iss
; It asks whether to install for this user or for everybody. For one user no administrator is
; needed, now or for updates. For everybody the app is in Program Files, and a new version comes
; as this installer again: `updater/install.rs` starts it with /UPDATE=1.
; The file name must not contain "rust-windows": the app replaces itself with such a file.

[Setup]
AppId=org.freeink.native
AppName=FreeInk
AppVersion={#Version}
AppPublisher=FreeInk
AppPublisherURL=https://freeink.huythedev.com/
AppSupportURL=https://github.com/freeink-app/freeink/issues
VersionInfoVersion={#Version}
DefaultDirName={code:Folder}
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
; The keys under HKCU below are cleaned up for whoever uninstalls.
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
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
; The app writes these for its user when it starts and they are not there, see `file_type.rs`.
Root: HKCU; Subkey: "Software\Classes\FreeInk.Native"; Flags: dontcreatekey uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "FreeInk.Native"; ValueData: ""; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\.freeink"; ValueType: string; ValueData: "FreeInk.Native"; Flags: uninsdeletevalue uninsdeletekeyifempty; Check: IsAdminInstallMode
Root: HKLM; Subkey: "Software\Classes\FreeInk.Native"; ValueType: string; ValueData: "FreeInk note"; Flags: uninsdeletekey; Check: IsAdminInstallMode
Root: HKLM; Subkey: "Software\Classes\FreeInk.Native\DefaultIcon"; ValueType: string; ValueData: """{app}\FreeInk.exe"",0"; Check: IsAdminInstallMode
Root: HKLM; Subkey: "Software\Classes\FreeInk.Native\shell\open\command"; ValueType: string; ValueData: """{app}\FreeInk.exe"" ""%1"""; Check: IsAdminInstallMode

[Run]
Filename: "{app}\FreeInk.exe"; Description: "{cm:LaunchProgram,FreeInk}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\FreeInk.exe"; Flags: nowait runasoriginaluser; Check: IsUpdate

[UninstallDelete]
Type: files; Name: "{app}\FreeInk.exe.bak"

[Code]
function Folder(Param: String): String;
begin
  if IsAdminInstallMode then
    Result := ExpandConstant('{autopf}\FreeInk')
  else
    { Where the old Electron app puts this one too, so that there is only one. }
    Result := ExpandConstant('{localappdata}\FreeInk Native');
end;

function IsUpdate: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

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
  if not IsUpdate and OldNotesWait then
  begin
    Answer := SuppressibleMsgBox(CustomMessage('OldNotes'), mbConfirmation, MB_YESNOCANCEL, IDCANCEL);
    if Answer = IDYES then
      ShellExec('open', 'https://freeink.huythedev.com/upgrade.html?lang=' + ActiveLanguage, '', '', SW_SHOWNORMAL, ewNoWait, Code);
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
