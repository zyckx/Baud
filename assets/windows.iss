[Setup]
AppId={{9D088535-BA0D-4FDB-A1AA-CCFFB8D840C3}
AppName=Baud
AppVersion={#Version}
AppPublisher=zyckx
AppPublisherURL=https://github.com/zyckx/Baud
AppUpdatesURL=https://github.com/zyckx/Baud/releases/latest
DefaultDirName={localappdata}\Programs\Baud
DefaultGroupName=Baud
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=Baud-{#Version}-windows-x64-setup
SetupIconFile=serial.ico
UninstallDisplayIcon={app}\baud.exe
VersionInfoVersion={#Version}.0
VersionInfoProductVersion={#Version}.0
VersionInfoDescription=Baud Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
#if FileExists(AddBackslash(CompilerPath) + "Languages\ChineseSimplified.isl")
Name: "zh"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Baud"; Filename: "{app}\baud.exe"
Name: "{autodesktop}\Baud"; Filename: "{app}\baud.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\baud.exe"; Description: "{cm:LaunchProgram,Baud}"; Flags: nowait postinstall skipifsilent
