; Spark installer for Windows. Installs for the current user, no admin needed.
; Build: ISCC.exe /DVersion=X.Z.Y packaging\windows\spark.iss
[Setup]
AppId={{8F1B5C2E-6A43-4B9D-9C57-2D0E7A1F4B63}
AppName=Spark
AppVersion={#Version}
AppPublisher=Spark contributors
AppPublisherURL=https://github.com/IkerPlays/Spark
DefaultDirName={localappdata}\Programs\Spark
DefaultGroupName=Spark
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
CloseApplications=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Spark-windows-x86_64-setup
UninstallDisplayIcon={app}\spark.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "..\..\target\release\spark.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Spark"; Filename: "{app}\spark.exe"
Name: "{userdesktop}\Spark"; Filename: "{app}\spark.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\spark.exe"; Description: "{cm:LaunchProgram,Spark}"; Flags: nowait postinstall skipifsilent
