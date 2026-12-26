; Inno Setup script: builds cherrycolallm-<version>-windows-x64-setup.exe.
; Per-user install (no admin prompt), adds the folder to the user's PATH.
; Build:  iscc /DAppVersion=1.0 /DCliDir=dist\cherrycolallm /DGuiExe=gui\target\release\cherrycolallm-gui.exe packaging\windows\cherrycolallm.iss
; CliDir is PyInstaller's one-folder build (cherrycolallm.exe and _internal; a
; one-file exe unpacks itself on every command, which the app runs a lot) with
; packaging/fetch-llamacpp.sh's llama.cpp in it, where cherrycolallm.exe looks
; for it (osdeps.bundled).
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef GuiExe
  #define GuiExe "..\..\gui\target\release\cherrycolallm-gui.exe"
#endif
#ifndef CliDir
  #define CliDir "..\..\dist\cherrycolallm"
#endif

[Setup]
AppId={{6F0D2A1C-3B7E-4C55-9A52-0C4E8D7B1A36}
AppName=CherryColaLLM
AppVersion={#AppVersion}
AppPublisher=Harsh Dabas
AppPublisherURL=https://github.com/itsHarshDabas/CherryColaLLM
DefaultDirName={localappdata}\Programs\CherryColaLLM
PrivilegesRequired=lowest
DisableProgramGroupPage=yes

SetupIconFile=..\..\gui\assets\icon.ico
UninstallDisplayIcon={app}\cherrycolallm-gui.exe
OutputBaseFilename=cherrycolallm-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesEnvironment=yes
UninstallDisplayName=CherryColaLLM

[Files]
Source: "{#CliDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs
Source: "README.txt"; DestDir: "{app}"; Flags: ignoreversion isreadme
Source: "{#GuiExe}"; DestDir: "{app}"; Flags: ignoreversion
; The old command name still works.
Source: "{#CliDir}\cherrycolallm.exe"; DestDir: "{app}"; DestName: "cherrycola.exe"; Flags: ignoreversion

[InstallDelete]
; Drop the files of an older version before copying the new ones.
Type: filesandordirs; Name: "{app}\_internal"
Type: filesandordirs; Name: "{app}\llama.cpp"

[Icons]
Name: "{autoprograms}\CherryColaLLM"; Filename: "{app}\cherrycolallm-gui.exe"
Name: "{autodesktop}\CherryColaLLM"; Filename: "{app}\cherrycolallm-gui.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"

[Run]
Filename: "{app}\cherrycolallm-gui.exe"; Description: "Open CherryColaLLM"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; \
  ValueData: "{olddata};{app}"; Check: NeedsAddPath(ExpandConstant('{app}'))

[Code]
function NeedsAddPath(Param: string): Boolean;
var
  OrigPath: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Lowercase(Param) + ';', ';' + Lowercase(OrigPath) + ';') = 0;
end;
