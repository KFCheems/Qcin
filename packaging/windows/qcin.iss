#ifndef MyAppVersion
  #define MyAppVersion "0.5.1"
#endif

[Setup]
AppId={{8F4C7B2A-9D31-4E56-A1C8-5B2E9F104D6A}
AppName=Qcin
AppVersion={#MyAppVersion}
AppVerName=Qcin {#MyAppVersion}
AppPublisher=KFCheems
AppPublisherURL=https://kfcheems.github.io/Qcin/
AppSupportURL=https://github.com/KFCheems/Qcin
AppUpdatesURL=https://github.com/KFCheems/Qcin
DefaultDirName={autopf}\Qcin
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\dist
OutputBaseFilename=qcin-windows-x86_64-setup
SetupIconFile=..\..\docs\favicon.ico
UninstallDisplayIcon={app}\qcin.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesEnvironment=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "addtopath"; Description: "Add Qcin to PATH (recommended)"; Flags: checkedonce

[Files]
Source: "..\..\target\release\qcin.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addtopath; Check: NeedsAddPath(ExpandConstant('{app}'))

[Code]
function NeedsAddPath(Param: string): boolean;
var
  OrigPath: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + UpperCase(Param) + ';', ';' + UpperCase(OrigPath) + ';') = 0;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  OrigPath, AppDir, NewPath: string;
  P: Integer;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    if RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
    begin
      AppDir := ExpandConstant('{app}');
      NewPath := OrigPath;
      P := Pos(';' + UpperCase(AppDir), UpperCase(NewPath));
      if P > 0 then
        Delete(NewPath, P, Length(AppDir) + 1)
      else
      begin
        P := Pos(UpperCase(AppDir) + ';', UpperCase(NewPath));
        if P > 0 then
          Delete(NewPath, P, Length(AppDir) + 1)
        else if UpperCase(NewPath) = UpperCase(AppDir) then
          NewPath := '';
      end;
      if NewPath <> OrigPath then
        RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', NewPath);
    end;
  end;
end;
