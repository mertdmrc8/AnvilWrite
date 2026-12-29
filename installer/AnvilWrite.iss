; AnvilWrite Windows Kurulum Betiği (Inno Setup 6)
; Varsayılan kurulum yeri: C:\Program Files\AnvilWrite (kullanıcı değiştirebilir)

#ifndef MyAppVersion
  #define MyAppVersion "3.12.4"
#endif

#define MyAppName "AnvilWrite"
#define MyAppPublisher "mertdmrc8"
#define MyAppURL "https://github.com/mertdmrc8/AnvilWrite"
#define MyAppExeName "AnvilWrite.exe"

[Setup]
AppId={{E8F3B421-9D6A-47B2-B104-6F82D7C3E915}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\{#MyAppName}
DisableDirPage=no
UsePreviousAppDir=yes
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=AnvilWrite-Setup-v{#MyAppVersion}
SetupIconFile=anvilwrite.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
ChangesAssociations=yes

[Languages]
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Masaüstünde kısayol oluştur"; GroupDescription: "Ek simgeler:"
Name: "contextmenu"; Description: "Sağ tık menüsüne 'AnvilWrite ile Aç' ekle (.docx, .rtf, .md, .txt)"; GroupDescription: "Windows entegrasyonu:"
Name: "assoc_docx"; Description: ".docx, .docm, .dotx, .dotm, .doc, .udf, .rtf ve .md dosyalarını AnvilWrite ile ilişkilendir"; GroupDescription: "Dosya ilişkilendirmeleri (İsteğe bağlı):"; Flags: unchecked

[InstallDelete]
Type: files; Name: "{app}\icons\*.ico"

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "anvilwrite.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "anvilwrite.ico"; DestDir: "{app}\icons"; DestName: "anvilwrite_v{#MyAppVersion}.ico"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icons\anvilwrite_v{#MyAppVersion}.ico"
Name: "{group}\AnvilWrite Kaldır"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icons\anvilwrite_v{#MyAppVersion}.ico"; Tasks: desktopicon

[Registry]
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.docx\shell\AnvilWrite"; ValueType: string; ValueData: "AnvilWrite ile Aç"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.docx\shell\AnvilWrite"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: contextmenu
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.docx\shell\AnvilWrite\command"; ValueType: string; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.md\shell\AnvilWrite"; ValueType: string; ValueData: "AnvilWrite ile Aç"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.md\shell\AnvilWrite"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: contextmenu
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.md\shell\AnvilWrite\command"; ValueType: string; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.txt\shell\AnvilWrite"; ValueType: string; ValueData: "AnvilWrite ile Aç"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.txt\shell\AnvilWrite"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: contextmenu
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.txt\shell\AnvilWrite\command"; ValueType: string; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.rtf\shell\AnvilWrite"; ValueType: string; ValueData: "AnvilWrite ile Aç"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.rtf\shell\AnvilWrite"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#MyAppExeName}"",0"; Tasks: contextmenu
Root: HKLM; Subkey: "Software\Classes\SystemFileAssociations\.rtf\shell\AnvilWrite\command"; ValueType: string; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

Root: HKLM; Subkey: "Software\Classes\AnvilWrite.Document"; ValueType: string; ValueData: "AnvilWrite Belgesi"; Tasks: assoc_docx; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\AnvilWrite.Document\DefaultIcon"; ValueType: string; ValueData: "{app}\anvilwrite.ico"; Tasks: assoc_docx
Root: HKLM; Subkey: "Software\Classes\AnvilWrite.Document\shell\open\command"; ValueType: string; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: assoc_docx
Root: HKLM; Subkey: "Software\Classes\.docx\OpenWithProgids"; ValueType: string; ValueName: "AnvilWrite.Document"; ValueData: ""; Tasks: assoc_docx; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\.docm\OpenWithProgids"; ValueType: string; ValueName: "AnvilWrite.Document"; ValueData: ""; Tasks: assoc_docx; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\.dotx\OpenWithProgids"; ValueType: string; ValueName: "AnvilWrite.Document"; ValueData: ""; Tasks: assoc_docx; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\.dotm\OpenWithProgids"; ValueType: string; ValueName: "AnvilWrite.Document"; ValueData: ""; Tasks: assoc_docx; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\.doc\OpenWithProgids"; ValueType: string; ValueName: "AnvilWrite.Document"; ValueData: ""; Tasks: assoc_docx; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\.udf\OpenWithProgids"; ValueType: string; ValueName: "AnvilWrite.Document"; ValueData: ""; Tasks: assoc_docx; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\.rtf\OpenWithProgids"; ValueType: string; ValueName: "AnvilWrite.Document"; ValueData: ""; Tasks: assoc_docx; Flags: uninsdeletevalue
Root: HKLM; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "AnvilWrite.Document"; ValueData: ""; Tasks: assoc_docx; Flags: uninsdeletevalue

[Run]
Filename: "{sys}\ie4uinit.exe"; Parameters: "-ClearIconCache"; Flags: runhidden nowait
Filename: "{sys}\ie4uinit.exe"; Parameters: "-show"; Flags: runhidden nowait
Filename: "{win}\explorer.exe"; Parameters: """{app}\{#MyAppExeName}"""; Description: "{#MyAppName} uygulamasını şimdi başlat"; Flags: nowait postinstall skipifsilent
Filename: "{win}\explorer.exe"; Parameters: """{app}\{#MyAppExeName}"""; Flags: nowait skipifnotsilent; Check: ShouldRelaunchAfterSilentUpdate

[Code]
function ShouldRelaunchAfterSilentUpdate: Boolean;
var
  I: Integer;
  Arg: String;
begin
  Result := True;
  for I := 1 to ParamCount do
  begin
    Arg := UpperCase(ParamStr(I));
    if (Arg = '/VERYSILENT') or (Arg = '/NOAUTOSTART') or (Arg = '/NOAUTOSTART=1') then
    begin
      Result := False;
      Exit;
    end;
  end;
end;
