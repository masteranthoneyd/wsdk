#define MyAppName "wsdk"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "wsdk"
#define MyAppExeName "wsdk.exe"

[Setup]
AppId={{3DD442C8-A446-4DAE-A29F-E4EE4A5D0B31}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={%USERPROFILE}\.wsdk
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=output
OutputBaseFilename=wsdk-setup-{#MyAppVersion}-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\bin\{#MyAppExeName}
WizardStyle=modern

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\wsdk.exe"; DestDir: "{app}\bin"; Flags: ignoreversion
Source: "..\shell\Wsdk.PowerShell.psm1"; DestDir: "{app}\shell"; Flags: ignoreversion
Source: "Wsdk.Integration.ps1"; DestDir: "{app}\installer"; Flags: ignoreversion

[Run]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\installer\Wsdk.Integration.ps1"" -Mode Install -Root ""{app}"""; Flags: runhidden waituntilterminated

[UninstallRun]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\installer\Wsdk.Integration.ps1"" -Mode Uninstall -Root ""{app}"""; Flags: runhidden waituntilterminated; RunOnceId: "RemoveWsdkIntegration"

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    if MsgBox('Also remove installed JDKs, archives, cached metadata, state, logs, and temporary data?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{%USERPROFILE}\.wsdk\candidates'), True, True, True);
      DelTree(ExpandConstant('{%USERPROFILE}\.wsdk\archives'), True, True, True);
      DelTree(ExpandConstant('{%USERPROFILE}\.wsdk\metadata'), True, True, True);
      DelTree(ExpandConstant('{%USERPROFILE}\.wsdk\state'), True, True, True);
      DelTree(ExpandConstant('{%USERPROFILE}\.wsdk\logs'), True, True, True);
      DelTree(ExpandConstant('{%USERPROFILE}\.wsdk\tmp'), True, True, True);
    end;
  end;
end;
