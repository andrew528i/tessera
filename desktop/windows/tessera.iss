#define Program "tessera-desktop.exe"
#define Version GetStringFileInfo(Files + "\" + Program, "ProductVersion")
#define Host "dev.panzer.tessera"
#define Site "https://github.com/andrew528i/tessera"

[Setup]
AppId={{6E0B3C8E-5E0D-4C0C-9E43-2B6B7F0A7D51}
AppName=Tessera
AppVersion={#Version}
AppPublisher=andrew528i
AppPublisherURL={#Site}
AppSupportURL={#Site}/issues
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={userpf}\Tessera
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
MinVersion=10.0.17763
CloseApplications=force
RestartApplications=no
SetupIconFile=tessera.ico
UninstallDisplayIcon={app}\{#Program}
UninstallDisplayName=Tessera
WizardStyle=modern dynamic
WizardImageFile=tessera-side.png
WizardSmallImageFile=tessera.png
ShowLanguageDialog=auto
OutputBaseFilename=Tessera-{#Version}-{#Arch}
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
en.KeepVault=Keep your vault on this computer?%n%nYes: your passwords stay here, and Tessera finds them when you install it again.%nNo: the vault is deleted from this computer.
en.DeleteVault=Delete the vault from this computer for good?%n%nIf no other device has it and you have no backup, your passwords are lost.
de.KeepVault=Den Tresor auf diesem Computer behalten?%n%nJa: Ihre Passwörter bleiben hier, und Tessera findet sie nach einer neuen Installation wieder.%nNein: Der Tresor wird von diesem Computer gelöscht.
de.DeleteVault=Den Tresor endgültig von diesem Computer löschen?%n%nWenn kein anderes Gerät ihn hat und Sie keine Sicherung haben, sind Ihre Passwörter verloren.
es.KeepVault=¿Conservar la bóveda en este ordenador?%n%nSí: tus contraseñas se quedan aquí y Tessera las encontrará cuando vuelvas a instalarla.%nNo: la bóveda se elimina de este ordenador.
es.DeleteVault=¿Eliminar definitivamente la bóveda de este ordenador?%n%nSi ningún otro dispositivo la tiene y no hay copia de seguridad, perderás tus contraseñas.
fr.KeepVault=Conserver le coffre-fort sur cet ordinateur ?%n%nOui : vos mots de passe restent ici et Tessera les retrouvera à la prochaine installation.%nNon : le coffre-fort est supprimé de cet ordinateur.
fr.DeleteVault=Supprimer définitivement le coffre-fort de cet ordinateur ?%n%nSi aucun autre appareil ne l'a et que vous n'avez pas de sauvegarde, vos mots de passe sont perdus.
it.KeepVault=Conservare la cassaforte su questo computer?%n%nSì: le password restano qui e Tessera le ritroverà alla prossima installazione.%nNo: la cassaforte viene eliminata da questo computer.
it.DeleteVault=Eliminare definitivamente la cassaforte da questo computer?%n%nSe nessun altro dispositivo la possiede e non c'è un backup, le password andranno perse.
ja.KeepVault=このコンピューターに保管庫を残しますか?%n%nはい: パスワードはここに残り、再インストールすると Tessera が見つけます。%nいいえ: 保管庫はこのコンピューターから削除されます。
ja.DeleteVault=このコンピューターから保管庫を完全に削除しますか?%n%n他のデバイスにもバックアップにもない場合、パスワードは失われます。
pl.KeepVault=Zachować sejf na tym komputerze?%n%nTak: hasła zostają tutaj, a Tessera znajdzie je po ponownej instalacji.%nNie: sejf zostanie usunięty z tego komputera.
pl.DeleteVault=Trwale usunąć sejf z tego komputera?%n%nJeśli nie ma go żadne inne urządzenie i nie masz kopii zapasowej, hasła przepadną.
ptbr.KeepVault=Manter o cofre neste computador?%n%nSim: suas senhas ficam aqui, e o Tessera as encontrará quando você o instalar de novo.%nNão: o cofre é excluído deste computador.
ptbr.DeleteVault=Excluir definitivamente o cofre deste computador?%n%nSe nenhum outro dispositivo o tiver e você não tiver backup, suas senhas serão perdidas.
ru.KeepVault=Оставить хранилище на этом компьютере?%n%nДа: пароли останутся здесь, и Tessera найдёт их после новой установки.%nНет: хранилище будет удалено с этого компьютера.
ru.DeleteVault=Удалить хранилище с этого компьютера навсегда?%n%nЕсли его нет на другом устройстве и нет резервной копии, пароли будут потеряны.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[InstallDelete]
Type: filesandordirs; Name: "{app}\qml"

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\Tessera"; Filename: "{app}\{#Program}"; AppUserModelID: "dev.panzer.tessera.Desktop"
Name: "{userdesktop}\Tessera"; Filename: "{app}\{#Program}"; AppUserModelID: "dev.panzer.tessera.Desktop"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Mozilla\NativeMessagingHosts\{#Host}"; ValueType: string; ValueData: "{app}\firefox.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Google\Chrome\NativeMessagingHosts\{#Host}"; ValueType: string; ValueData: "{app}\chromium.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Edge\NativeMessagingHosts\{#Host}"; ValueType: string; ValueData: "{app}\chromium.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Chromium\NativeMessagingHosts\{#Host}"; ValueType: string; ValueData: "{app}\chromium.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\{#Host}"; ValueType: string; ValueData: "{app}\chromium.json"; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#Program}"; Description: "{cm:LaunchProgram,Tessera}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#Program}"; Parameters: "--service"; Flags: nowait; Check: RanBeforeSilentUpdate

[Code]
var
  Ran, DeletesVault: Boolean;

function Quit: Boolean;
var
  Code: Integer;
begin
  Result := FileExists(ExpandConstant('{app}\{#Program}'))
    and Exec(ExpandConstant('{app}\{#Program}'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code)
    and (Code = 0);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Ran := Quit;
  Result := '';
end;

function RanBeforeSilentUpdate: Boolean;
begin
  Result := Ran and WizardSilent;
end;

function VaultMayGo: Boolean;
begin
  Result := DirExists(ExpandConstant('{localappdata}\Tessera'))
    and (SuppressibleMsgBox(CustomMessage('KeepVault'), mbConfirmation, MB_YESNO, IDYES) = IDNO)
    and (SuppressibleMsgBox(CustomMessage('DeleteVault'), mbCriticalError, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Code: Integer;
begin
  if Step = usUninstall then
  begin
    DeletesVault := VaultMayGo;
    Quit;
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im tessera-browser-host.exe /fi "USERNAME eq ' + GetUserNameString + '"', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Sleep(1500);
  end;
  if Step = usPostUninstall then
  begin
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Tessera');
    if DeletesVault then
      DelTree(ExpandConstant('{localappdata}\Tessera'), True, True, True);
  end;
end;
