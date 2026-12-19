#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif
#ifndef MyAppArch
  #define MyAppArch "x86_64"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\windows\PanEye-0.1.0-windows-x86_64"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist\windows"
#endif
#ifndef IconFile
  #define IconFile "..\..\assets\icon\PanEye.ico"
#endif

[Setup]
AppId={{8F9D4A7C-9A2E-4E49-9B0D-7C3F5A92E114}
AppName=PanEye
AppVersion={#MyAppVersion}
AppVerName=PanEye {#MyAppVersion}
AppPublisher=PanEye Contributors
AppPublisherURL=https://github.com/laynotes/PanEye
DefaultDirName={autopf}\PanEye
DefaultGroupName=PanEye
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#OutputDir}
OutputBaseFilename=PanEye-{#MyAppVersion}-windows-{#MyAppArch}-setup
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\PanEye.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible arm64
#if MyAppArch == "aarch64"
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesInstallIn64BitMode=x64compatible
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "Launch PanEye automatically when signing in to Windows"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: "{#SourceDir}\PanEye.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.en.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\PanEye"; Filename: "{app}\PanEye.exe"
Name: "{group}\Uninstall PanEye"; Filename: "{uninstallexe}"
Name: "{autodesktop}\PanEye"; Filename: "{app}\PanEye.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "PanEye"; ValueData: """{app}\PanEye.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\PanEye.exe"; Description: "{cm:LaunchProgram,PanEye}"; Flags: nowait postinstall skipifsilent
