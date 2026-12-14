; Nuvora Windows x64 Installer Script (Inno Setup 6)
; Product: Nuvora — Explore Beyond.

#ifndef MyAppVersion
  #define MyAppVersion "1.0.0"
#endif
#ifndef MyAppNumericVersion
  #define MyAppNumericVersion MyAppVersion
#endif
#ifndef OutputFilename
  #define OutputFilename "Nuvora-Setup-x64"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif
#ifndef RepoRoot
  #define RepoRoot ".."
#endif

#define MyAppName "Nuvora"
#define MyAppPublisher "Nuvora"
#define MyAppTagline "Explore Beyond."
#define MyAppURL "https://github.com/detonnn/Nuvora"
#define MyAppExeName "Nuvora.exe"

[Setup]
AppId={{8E4C7D2A-5F19-4B63-9C84-2D7A1E9F3B50}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
AppComments={#MyAppTagline}
AppCopyright=Copyright (c) 2026 Nuvora
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog commandline
#if VER >= EncodeVer(6, 3, 0)
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#else
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
#endif
LicenseFile={#RepoRoot}\LICENSE
SetupIconFile={#RepoRoot}\ui\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Uninstallable=yes
OutputDir={#OutputDir}
OutputBaseFilename={#OutputFilename}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
VersionInfoVersion={#MyAppNumericVersion}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppName} Setup — {#MyAppTagline}
VersionInfoProductName={#MyAppName}
VersionInfoProductTextVersion={#MyAppVersion}
VersionInfoCopyright=Copyright (c) 2026 Nuvora

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; Application executable and static metadata only.
; Persistent user data (%LOCALAPPDATA%\Nuvora) is intentionally untouched on upgrade and uninstall.
Source: "{#RepoRoot}\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\ui\icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Comment: "{#MyAppName} — {#MyAppTagline}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon; Comment: "{#MyAppName} — {#MyAppTagline}"

[Registry]
; Register Nuvora in Windows Default Apps (HTTP, HTTPS, .htm, .html)
Root: HKA; Subkey: "Software\Classes\NuvoraHTML"; ValueType: string; ValueName: ""; ValueData: "Nuvora Web Document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\NuvoraHTML\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"",0"
Root: HKA; Subkey: "Software\Classes\NuvoraHTML\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora"; ValueType: string; ValueName: ""; ValueData: "{#MyAppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"",0"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#MyAppName}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{#MyAppName} — {#MyAppTagline}"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: """{app}\{#MyAppExeName}"",0"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "NuvoraHTML"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "NuvoraHTML"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "NuvoraHTML"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Nuvora\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "NuvoraHTML"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Nuvora"; ValueData: "Software\Clients\StartMenuInternet\Nuvora\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  WEBVIEW2_CLIENT_GUID = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  WEBVIEW2_BOOTSTRAPPER_URL = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703';
  WEBVIEW2_INFO_URL = 'https://developer.microsoft.com/microsoft-edge/webview2/';

var
  DownloadPage: TDownloadWizardPage;
  ShouldBootstrapWebView2: Boolean;

function IsValidWebView2Version(const Ver: String): Boolean;
var
  Trimmed: String;
begin
  Trimmed := Trim(Ver);
  Result := (Trimmed <> '') and (Trimmed <> '0.0.0.0');
end;

function IsWebView2RuntimeInstalled(): Boolean;
var
  Pv: String;
  SubKeyWow64: String;
  SubKeyNative: String;
begin
  Result := False;
  SubKeyWow64 := 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\' + WEBVIEW2_CLIENT_GUID;
  SubKeyNative := 'SOFTWARE\Microsoft\EdgeUpdate\Clients\' + WEBVIEW2_CLIENT_GUID;

  if RegQueryStringValue(HKLM, SubKeyWow64, 'pv', Pv) and IsValidWebView2Version(Pv) then
  begin
    Result := True;
    Exit;
  end;

  if RegQueryStringValue(HKLM, SubKeyNative, 'pv', Pv) and IsValidWebView2Version(Pv) then
  begin
    Result := True;
    Exit;
  end;

  if RegQueryStringValue(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\' + WEBVIEW2_CLIENT_GUID, 'pv', Pv) and IsValidWebView2Version(Pv) then
  begin
    Result := True;
    Exit;
  end;
end;

procedure InitializeWizard;
begin
  ShouldBootstrapWebView2 := False;
  DownloadPage := CreateDownloadPage(
    SetupMessage(msgWizardPreparing),
    'Downloading official Microsoft Edge WebView2 Evergreen Runtime Bootstrapper...',
    nil
  );
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Choice: Integer;
begin
  Result := True;
  if CurPageID = wpReady then
  begin
    ShouldBootstrapWebView2 := False;
    if not IsWebView2RuntimeInstalled() then
    begin
      Choice := SuppressibleMsgBox(
        'Nuvora requires the Microsoft Edge WebView2 Runtime, which was not detected on this computer.' + #13#10#13#10 +
        'Would you like Setup to download and run Microsoft''s official WebView2 Evergreen Bootstrapper automatically?' + #13#10 +
        '(' + WEBVIEW2_BOOTSTRAPPER_URL + ')',
        mbConfirmation,
        MB_YESNO,
        IDYES
      );
      if Choice = IDYES then
      begin
        DownloadPage.Clear;
        DownloadPage.Add(WEBVIEW2_BOOTSTRAPPER_URL, 'MicrosoftEdgeWebview2Setup.exe', '');
        DownloadPage.Show;
        try
          try
            DownloadPage.Download;
            ShouldBootstrapWebView2 := True;
          except
            SuppressibleMsgBox(
              'Could not download the Microsoft Edge WebView2 Bootstrapper automatically.' + #13#10#13#10 +
              'Nuvora will finish installing, and you can install WebView2 Runtime manually from:' + #13#10 +
              WEBVIEW2_INFO_URL,
              mbError,
              MB_OK,
              IDOK
            );
          end;
        finally
          DownloadPage.Hide;
        end;
      end;
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  BootstrapperPath: String;
  ResultCode: Integer;
begin
  if (CurStep = ssInstall) and ShouldBootstrapWebView2 and (not IsWebView2RuntimeInstalled()) then
  begin
    BootstrapperPath := ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe');
    if FileExists(BootstrapperPath) then
    begin
      WizardForm.StatusLabel.Caption := 'Installing Microsoft Edge WebView2 Runtime...';
      if (not Exec(BootstrapperPath, '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, ResultCode)) or (ResultCode <> 0) then
      begin
        SuppressibleMsgBox(
          'Microsoft Edge WebView2 Runtime installation returned code ' + IntToStr(ResultCode) + '.' + #13#10#13#10 +
          'If Nuvora does not launch, please install WebView2 Runtime from:' + #13#10 +
          WEBVIEW2_INFO_URL,
          mbInformation,
          MB_OK,
          IDOK
        );
      end;
    end;
  end;
end;
