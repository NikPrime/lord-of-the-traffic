; Lord of the Traffic — Official Inno Setup 6 Installer Script

#define MyAppName "Lord of the traffic"
#define MyAppVersion "1.2.0"
#define MyAppExeName "Lord of the traffic.exe"
#define MyAppURL "https://github.com/NikPrime/lord-of-the-traffic"

[Setup]
AppId={{8E4C7D2A-9B1F-4F3A-A2E1-6D8C4B5A7E90}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=NikPrime
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
DefaultDirName={localappdata}\Lord of the traffic
DisableDirPage=yes
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutDir}
OutputBaseFilename=Lord-of-the-Traffic-Setup-v{#MyAppVersion}
SetupIconFile={#StageDir}\lord-of-the-traffic.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "tunservice"; Description: "Установить службу TUN (VPN на весь ПК, потребует права администратора)"; GroupDescription: "Дополнительно"

[Files]
Source: "{#StageDir}\Lord of the traffic.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\verge-mihomo.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\lord-of-the-traffic.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\resources\*"; DestDir: "{app}\resources"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#StageDir}\config\*"; DestDir: "{app}\config"; Flags: ignoreversion recursesubdirs createallsubdirs

; Copy clean tuned DNS/TUN configs & geo databases to %APPDATA% only if missing
Source: "{#StageDir}\config\dns_config.yaml"; DestDir: "{userappdata}\io.github.clash-verge-rev.clash-verge-rev"; Flags: onlyifdoesntexist
Source: "{#StageDir}\config\tun_config.yaml"; DestDir: "{userappdata}\io.github.clash-verge-rev.clash-verge-rev"; DestName: "config.yaml"; Flags: onlyifdoesntexist
Source: "{#StageDir}\resources\geoip.dat"; DestDir: "{userappdata}\io.github.clash-verge-rev.clash-verge-rev"; Flags: onlyifdoesntexist
Source: "{#StageDir}\resources\geosite.dat"; DestDir: "{userappdata}\io.github.clash-verge-rev.clash-verge-rev"; Flags: onlyifdoesntexist
Source: "{#StageDir}\resources\Country.mmdb"; DestDir: "{userappdata}\io.github.clash-verge-rev.clash-verge-rev"; Flags: onlyifdoesntexist
Source: "{#StageDir}\resources\ASN.mmdb"; DestDir: "{userappdata}\io.github.clash-verge-rev.clash-verge-rev"; Flags: onlyifdoesntexist

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\lord-of-the-traffic.ico"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\lord-of-the-traffic.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\resources\clash-verge-service-install.exe"; WorkingDir: "{app}\resources"; Flags: runascurrentuser waituntilterminated skipifsilent; Tasks: tunservice
Filename: "{app}\{#MyAppExeName}"; Description: "Запустить {#MyAppName}"; Flags: nowait postinstall skipifsilent
