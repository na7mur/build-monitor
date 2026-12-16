; Spine. Copyright (c) 2026 Red CodeK, part of Spine. All rights reserved.
; Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
#define Version "0.5.0"
#define Brand "Red CodeK"

[Setup]
AppId={{7C1D9B52-6E0E-4C55-9C0B-5B1E0F6A2D31}
AppName=Spine
AppVersion={#Version}
AppVerName=Spine {#Version}
AppPublisher={#Brand}
AppCopyright=Copyright (c) 2026 {#Brand} and na7mur. All rights reserved.
VersionInfoCompany={#Brand}
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Spine
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
WizardStyle=modern
WizardImageFile=..\assets\wizard.bmp
WizardSmallImageFile=..\assets\small.bmp
SetupIconFile=..\assets\spine.ico
UninstallDisplayIcon={app}\spine.exe
UninstallDisplayName=Spine by nazmur
LicenseFile=..\LICENSE
OutputDir=..\out
OutputBaseFilename=Spine-Core
Compression=lzma2/max
SolidCompression=yes
ArchitecturesAllowed=x64compatible
; Spine has no window to ask to close: the code below stops it and starts it again, with no prompt.
CloseApplications=no

[Messages]
WelcomeLabel1=Spine by {#Brand}
WelcomeLabel2=A lightweight build watcher.%n%nSee progress, catch the first error at once and find slow spots, without reading logs. Your AI can see the same.%n%nEverything stays on this PC.
FinishedHeadingLabel=Spine is ready
FinishedLabel=It watches builds and tests in the background and keeps itself up to date. Open it any time from the Start menu.

[Tasks]
Name: startup; Description: "Start Spine when I sign in (no window)"
Name: desktop; Description: "Add a desktop shortcut"; Flags: unchecked
Name: claude; Description: "Connect Claude Code (MCP server, skill and status line; needs Python)"; Check: HasClaude

[Files]
Source: "..\target\release\spine.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\out\spine-remove.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\check.py"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\mcp_server.py"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\export_chat.py"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\update.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\claude-connect.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\examples\*"; DestDir: "{app}\examples"; Flags: ignoreversion
Source: "..\skill\*"; DestDir: "{app}\skill"; Flags: ignoreversion recursesubdirs
Source: "..\mod\*"; DestDir: "{app}\mod"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{userprograms}\Spine"; Filename: "{app}\spine.exe"
Name: "{userdesktop}\Spine"; Filename: "{app}\spine.exe"; Tasks: desktop
Name: "{userstartup}\Spine"; Filename: "{app}\spine.exe"; Parameters: "--background"; Tasks: startup

[Run]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\claude-connect.ps1"""; Flags: runhidden waituntilterminated; StatusMsg: "Connecting Claude Code..."; Tasks: claude
Filename: "{app}\spine.exe"; Description: "Launch Spine now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\claude-connect.ps1"" -Remove"; Flags: runhidden waituntilterminated; RunOnceId: "claude"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\__pycache__"
Type: files; Name: "{app}\spine.exe.old"
Type: files; Name: "{app}\connected.txt"

[Code]
function HasClaude: Boolean;
begin
  Result := DirExists(ExpandConstant('{%USERPROFILE}\.claude'));
end;

var
  WasRunning: Boolean;

function IsRunning: Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{cmd}'), '/c tasklist /nh /fi "imagename eq spine.exe" | find /i "spine.exe"', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

// Asks Spine to quit, then ends any copy still running from the install folder (never another spine.exe).
procedure StopSpine;
var
  Code: Integer;
  Exe, Script: String;
begin
  Exe := ExpandConstant('{app}\spine.exe');
  if not FileExists(Exe) then
    exit;
  Exec(Exe, '--stop', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(800);
  StringChangeEx(Exe, '''', '''''', True);
  Script := '$p = Get-Process spine -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq ''' + Exe + ''' }; if ($p) { $p | Stop-Process -Force; $p | Wait-Process -Timeout 5 }';
  Exec(ExpandConstant('{sysnative}\WindowsPowerShell\v1.0\powershell.exe'), '-NoProfile -Command "' + Script + '"', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Exe: String;
begin
  WasRunning := FileExists(ExpandConstant('{app}\spine.exe')) and IsRunning;
  StopSpine;
  // Whatever still holds it, a running program can be renamed: the install never stops on it.
  Exe := ExpandConstant('{app}\spine.exe');
  DeleteFile(Exe + '.old');
  if FileExists(Exe) and not DeleteFile(Exe) then
    RenameFile(Exe, Exe + '.old');
  Result := '';
end;

// Windows "Installed apps" opens Spine's own uninstall window.
procedure OwnUninstaller;
begin
  RegWriteStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C1D9B52-6E0E-4C55-9C0B-5B1E0F6A2D31}_is1',
    'UninstallString', '"' + ExpandConstant('{app}\spine-remove.exe') + '"');
end;

// Put it back the way it was: running in the background.
procedure CurStepChanged(Step: TSetupStep);
var
  Code: Integer;
begin
  if Step = ssPostInstall then
    OwnUninstaller;
  if (Step = ssPostInstall) and (WasRunning or WizardSilent) then
    Exec(ExpandConstant('{app}\spine.exe'), '--background', '', SW_HIDE, ewNoWait, Code);
end;

function InitializeUninstall: Boolean;
begin
  StopSpine;
  Result := True;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if (Step = usPostUninstall) and not UninstallSilent then
    if MsgBox('Also delete your Spine run history, logs and settings?' + #13#10 + #13#10 + 'Choose No to keep them for next time.',
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{localappdata}\Spine'), True, True, True);
end;
