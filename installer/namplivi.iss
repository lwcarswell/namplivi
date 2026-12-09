; Namplivi's installer, namplivi_setup.exe, for Inno Setup 6. scripts\build_installer.cmd compiles it
; and gives it Namplivi's version and the folder of what it installs, build\release, which
; scripts\build_release.cmd fills; nothing here writes them.
;
; The file is UTF-8 with its byte order mark, which the texts of the seven languages need.
;
; A silent installation, as an update runs it: namplivi_setup.exe /VERYSILENT /NORESTART
; /LOG="%LOCALAPPDATA%\Namplivi\setup.log". The log's folder must exist: Setup otherwise stops on a
; message box before it installs anything.

#ifndef AppVersion
  #error AppVersion is not defined: build the installer with scripts\build_installer.cmd
#endif
#ifndef Release
  #error Release is not defined: build the installer with scripts\build_installer.cmd
#endif
; The code below reads Windows's structures at the sizes and places of a 32-bit program, which the
; Setup of Inno Setup 6 is: another major version is refused until that code is read again.
#if Ver < EncodeVer(6, 7, 4) || Ver >= EncodeVer(7, 0, 0)
  #error This script is written for Inno Setup 6, from 6.7.4 on
#endif

; What finds the installation before this one: the folder a silent update installs to, and the entry
; Windows's settings uninstall. It never changes.
#define AppId "B3F0D7A2-5C61-4E8B-9A47-2D1C6F8E0B39"

[Setup]
AppId={#AppId}
AppName=Namplivi
AppVersion={#AppVersion}
AppVerName=Namplivi {#AppVersion}
VersionInfoVersion={#AppVersion}
OutputDir=..\build\installer
OutputBaseFilename=namplivi_setup
Compression=lzma2/max
SolidCompression=yes

; A 64-bit Windows on an x64 processor, Windows 10 at least, and the Program Files of 64-bit programs.
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0
PrivilegesRequired=admin
DefaultDirName={autopf}\Namplivi

; The pages: the folder, the desktop shortcut, then one confirmation, the same over an installation
; as at a first one: Setup opens a later page with the focus on no control, and a screen reader then
; says its heading alone. An installation found by its identifier gives its folder and what was
; chosen for the shortcut, proposed on those pages and taken as they are by a silent update.
DisableWelcomePage=yes
DisableDirPage=no
UsePreviousAppDir=yes
UsePreviousTasks=yes
DisableProgramGroupPage=yes
DisableReadyPage=no
AlwaysShowDirOnReadyPage=yes
ShowLanguageDialog=no
LanguageDetectionMethod=uilanguage

UninstallDisplayName=Namplivi
UninstallDisplayIcon={app}\namplivi.exe

; The installation writes, and the uninstallation removes, the plugin's way to the application and
; files of the account that runs it, on purpose: the compiler's warning about a user's areas in an
; installation for all users does not apply.
UsedUserAreasWarning=no

; Windows's Restart Manager stays out: it would close Namplivi before the code below has asked, and
; the uninstaller never calls it. The code below asks, then has Namplivi close by its own Quit.
CloseApplications=no
RestartApplications=no

[Languages]
; English first: the language Setup falls back to when Windows speaks none of the seven.
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "pt_BR"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"

[Messages]
; Inno Setup's French text for the last page names icons on the desktop, where there may be none.
fr.FinishedLabel=L’assistant a terminé l’installation de [name] sur votre ordinateur. L’application peut être lancée à l’aide des raccourcis installés.

[CustomMessages]
; The installer's own texts, outside Namplivi's catalogues: one block per language, in the order of
; [Languages], each text as `language.Key=text`. A text is added at the end of each of the seven
; blocks, never to some of them alone.

; English
en.RunningAskInstall=Namplivi is running. To install, Setup has to close it, as File, Exit does: if the chain has unsaved changes, Namplivi asks first whether to save them.%n%nClose Namplivi and install?
en.RunningAskUninstall=Namplivi is running. To uninstall it, it has to be closed first, as File, Exit does: if the chain has unsaved changes, Namplivi asks first whether to save them.%n%nClose Namplivi and uninstall it?
en.RunningDialog=Namplivi was not closed: one of its dialogs is waiting for an answer. Answer it, or quit Namplivi with File, Exit, then try again.
en.RunningKept=Namplivi was not closed: its question about the unsaved changes was cancelled. Quit Namplivi with File, Exit, then try again.
en.RunningNotClosed=Namplivi could not be closed. Quit it with File, Exit, then try again.
en.RuntimeTitle=Microsoft's Visual C++ runtime
en.RuntimeDownloading=Namplivi needs a recent Visual C++ runtime from Microsoft, which this computer does not have. The installer is downloading it from Microsoft.
en.RuntimeInstalling=The installer is installing Microsoft's Visual C++ runtime.
en.RuntimeNotDownloaded=Namplivi needs a recent Visual C++ runtime from Microsoft, which this computer does not have, and the installer could not download it from Microsoft.%n%n%1%n%nNothing was installed. With this computer connected to the Internet, the installation can be started again.
en.RuntimeRefused=The file received for Microsoft's Visual C++ runtime is not signed by Microsoft. The installer deleted it without running it.%n%nNothing was installed.
en.RuntimeFailed=The installation of Microsoft's Visual C++ runtime failed, with code %2. %1%n%nNothing was installed.
en.EraseTheUsersFiles=Also erase Namplivi's settings and the sample rates you agreed to for models?%n%nYes erases them. No keeps them for a later installation of Namplivi. Your files in Documents\Namplivi are kept either way.
en.NoAVX2=This processor does not support the AVX2 instructions Namplivi needs. Namplivi cannot run on this computer.

; French
fr.RunningAskInstall=Namplivi est en cours d’exécution. Pour installer, il faut le fermer, comme le fait Fichier, Quitter : si la chaîne a des modifications non enregistrées, Namplivi demande d’abord s’il faut les enregistrer.%n%nFermer Namplivi et installer ?
fr.RunningAskUninstall=Namplivi est en cours d’exécution. Pour le désinstaller, il faut d’abord le fermer, comme le fait Fichier, Quitter : si la chaîne a des modifications non enregistrées, Namplivi demande d’abord s’il faut les enregistrer.%n%nFermer Namplivi et le désinstaller ?
fr.RunningDialog=Namplivi n’a pas été fermé : une de ses boîtes de dialogue attend une réponse. Répondez-y, ou quittez Namplivi par Fichier, Quitter, puis recommencez.
fr.RunningKept=Namplivi n’a pas été fermé : sa question sur les modifications non enregistrées a été annulée. Quittez Namplivi par Fichier, Quitter, puis recommencez.
fr.RunningNotClosed=Namplivi n’a pas pu être fermé. Quittez-le par Fichier, Quitter, puis recommencez.
fr.RuntimeTitle=Le runtime Visual C++ de Microsoft
fr.RuntimeDownloading=Namplivi a besoin d’un runtime Visual C++ récent de Microsoft, que cet ordinateur n’a pas. L’installeur le télécharge chez Microsoft.
fr.RuntimeInstalling=L’installeur installe le runtime Visual C++ de Microsoft.
fr.RuntimeNotDownloaded=Namplivi a besoin d’un runtime Visual C++ récent de Microsoft, que cet ordinateur n’a pas, et l’installeur n’a pas pu le télécharger chez Microsoft.%n%n%1%n%nRien n’a été installé. Une fois cet ordinateur connecté à Internet, l’installation peut être relancée.
fr.RuntimeRefused=Le fichier reçu pour le runtime Visual C++ de Microsoft n’est pas signé par Microsoft. L’installeur l’a effacé sans le lancer.%n%nRien n’a été installé.
fr.RuntimeFailed=L’installation du runtime Visual C++ de Microsoft a échoué, avec le code %2. %1%n%nRien n’a été installé.
fr.EraseTheUsersFiles=Effacer aussi les réglages de Namplivi et les fréquences d’échantillonnage acceptées pour des modèles ?%n%nOui les efface. Non les garde pour une prochaine installation de Namplivi. Vos fichiers dans Documents\Namplivi sont gardés dans les deux cas.
fr.NoAVX2=Ce processeur ne gère pas les instructions AVX2, dont Namplivi a besoin. Namplivi ne peut pas fonctionner sur cet ordinateur.

; German
de.RunningAskInstall=Namplivi wird gerade ausgeführt. Für die Installation muss es geschlossen werden, wie mit Datei, Beenden: Hat die Kette ungespeicherte Änderungen, fragt Namplivi zuerst, ob sie gespeichert werden sollen.%n%nNamplivi schließen und installieren?
de.RunningAskUninstall=Namplivi wird gerade ausgeführt. Für die Deinstallation muss es zuerst geschlossen werden, wie mit Datei, Beenden: Hat die Kette ungespeicherte Änderungen, fragt Namplivi zuerst, ob sie gespeichert werden sollen.%n%nNamplivi schließen und deinstallieren?
de.RunningDialog=Namplivi wurde nicht geschlossen: Einer seiner Dialoge wartet auf eine Antwort. Beantworten Sie ihn oder beenden Sie Namplivi mit Datei, Beenden, und versuchen Sie es dann erneut.
de.RunningKept=Namplivi wurde nicht geschlossen: Seine Frage zu den ungespeicherten Änderungen wurde abgebrochen. Beenden Sie Namplivi mit Datei, Beenden, und versuchen Sie es dann erneut.
de.RunningNotClosed=Namplivi konnte nicht geschlossen werden. Beenden Sie es mit Datei, Beenden, und versuchen Sie es dann erneut.
de.RuntimeTitle=Die Visual C++-Laufzeit von Microsoft
de.RuntimeDownloading=Namplivi braucht eine aktuelle Visual C++-Laufzeit von Microsoft, die dieser Computer nicht hat. Das Installationsprogramm lädt sie bei Microsoft herunter.
de.RuntimeInstalling=Das Installationsprogramm installiert die Visual C++-Laufzeit von Microsoft.
de.RuntimeNotDownloaded=Namplivi braucht eine aktuelle Visual C++-Laufzeit von Microsoft, die dieser Computer nicht hat, und das Installationsprogramm konnte sie nicht bei Microsoft herunterladen.%n%n%1%n%nEs wurde nichts installiert. Sobald dieser Computer mit dem Internet verbunden ist, kann die Installation erneut gestartet werden.
de.RuntimeRefused=Die für die Visual C++-Laufzeit von Microsoft erhaltene Datei ist nicht von Microsoft signiert. Das Installationsprogramm hat sie gelöscht, ohne sie auszuführen.%n%nEs wurde nichts installiert.
de.RuntimeFailed=Die Installation der Visual C++-Laufzeit von Microsoft ist fehlgeschlagen, mit dem Code %2. %1%n%nEs wurde nichts installiert.
de.EraseTheUsersFiles=Auch die Einstellungen von Namplivi und die für Modelle akzeptierten Abtastraten löschen?%n%nJa löscht sie. Nein behält sie für eine spätere Installation von Namplivi. Ihre Dateien in Dokumente\Namplivi bleiben in beiden Fällen erhalten.
de.NoAVX2=Dieser Prozessor unterstützt die AVX2-Befehle nicht, die Namplivi benötigt. Namplivi kann auf diesem Computer nicht ausgeführt werden.

; Spanish
es.RunningAskInstall=Namplivi se está ejecutando. Para instalar, hay que cerrarlo, como hace Archivo, Salir: si la cadena tiene cambios sin guardar, Namplivi pregunta antes si hay que guardarlos.%n%n¿Cerrar Namplivi e instalar?
es.RunningAskUninstall=Namplivi se está ejecutando. Para desinstalarlo, primero hay que cerrarlo, como hace Archivo, Salir: si la cadena tiene cambios sin guardar, Namplivi pregunta antes si hay que guardarlos.%n%n¿Cerrar Namplivi y desinstalarlo?
es.RunningDialog=Namplivi no se ha cerrado: uno de sus cuadros de diálogo espera una respuesta. Respóndalo, o salga de Namplivi con Archivo, Salir, y vuelva a intentarlo.
es.RunningKept=Namplivi no se ha cerrado: se canceló su pregunta sobre los cambios sin guardar. Salga de Namplivi con Archivo, Salir, y vuelva a intentarlo.
es.RunningNotClosed=No se ha podido cerrar Namplivi. Salga de él con Archivo, Salir, y vuelva a intentarlo.
es.RuntimeTitle=El runtime de Visual C++ de Microsoft
es.RuntimeDownloading=Namplivi necesita un runtime de Visual C++ reciente de Microsoft, que este equipo no tiene. El instalador lo está descargando de Microsoft.
es.RuntimeInstalling=El instalador está instalando el runtime de Visual C++ de Microsoft.
es.RuntimeNotDownloaded=Namplivi necesita un runtime de Visual C++ reciente de Microsoft, que este equipo no tiene, y el instalador no pudo descargarlo de Microsoft.%n%n%1%n%nNo se instaló nada. Con este equipo conectado a Internet, la instalación puede iniciarse de nuevo.
es.RuntimeRefused=El archivo recibido para el runtime de Visual C++ de Microsoft no está firmado por Microsoft. El instalador lo eliminó sin ejecutarlo.%n%nNo se instaló nada.
es.RuntimeFailed=Falló la instalación del runtime de Visual C++ de Microsoft, con el código %2. %1%n%nNo se instaló nada.
es.EraseTheUsersFiles=¿Borrar también los ajustes de Namplivi y las frecuencias de muestreo aceptadas para modelos?%n%nSí los borra. No los conserva para una próxima instalación de Namplivi. Sus archivos en Documentos\Namplivi se conservan en ambos casos.
es.NoAVX2=Este procesador no admite las instrucciones AVX2 que Namplivi necesita. Namplivi no puede funcionar en este equipo.

; Italian
it.RunningAskInstall=Namplivi è in esecuzione. Per installare bisogna chiuderlo, come fa File, Esci: se la catena ha modifiche non salvate, Namplivi chiede prima se salvarle.%n%nChiudere Namplivi e installare?
it.RunningAskUninstall=Namplivi è in esecuzione. Per disinstallarlo bisogna prima chiuderlo, come fa File, Esci: se la catena ha modifiche non salvate, Namplivi chiede prima se salvarle.%n%nChiudere Namplivi e disinstallarlo?
it.RunningDialog=Namplivi non è stato chiuso: una delle sue finestre di dialogo attende una risposta. Rispondi, oppure esci da Namplivi con File, Esci, poi riprova.
it.RunningKept=Namplivi non è stato chiuso: la sua domanda sulle modifiche non salvate è stata annullata. Esci da Namplivi con File, Esci, poi riprova.
it.RunningNotClosed=Non è stato possibile chiudere Namplivi. Esci da Namplivi con File, Esci, poi riprova.
it.RuntimeTitle=Il runtime di Visual C++ di Microsoft
it.RuntimeDownloading=Namplivi ha bisogno di un runtime di Visual C++ recente di Microsoft, che questo computer non ha. Il programma di installazione lo sta scaricando da Microsoft.
it.RuntimeInstalling=Il programma di installazione sta installando il runtime di Visual C++ di Microsoft.
it.RuntimeNotDownloaded=Namplivi ha bisogno di un runtime di Visual C++ recente di Microsoft, che questo computer non ha, e il programma di installazione non è riuscito a scaricarlo da Microsoft.%n%n%1%n%nNon è stato installato nulla. Con questo computer connesso a Internet, l’installazione può essere avviata di nuovo.
it.RuntimeRefused=Il file ricevuto per il runtime di Visual C++ di Microsoft non è firmato da Microsoft. Il programma di installazione lo ha eliminato senza eseguirlo.%n%nNon è stato installato nulla.
it.RuntimeFailed=L’installazione del runtime di Visual C++ di Microsoft non è riuscita, con il codice %2. %1%n%nNon è stato installato nulla.
it.EraseTheUsersFiles=Cancellare anche le impostazioni di Namplivi e le frequenze di campionamento accettate per i modelli?%n%nSì le cancella. No le conserva per una prossima installazione di Namplivi. I tuoi file in Documenti\Namplivi vengono conservati in entrambi i casi.
it.NoAVX2=Questo processore non supporta le istruzioni AVX2 di cui Namplivi ha bisogno. Namplivi non può funzionare su questo computer.

; Portuguese of Brazil
pt_BR.RunningAskInstall=O Namplivi está em execução. Para instalar, é preciso fechá-lo, como faz Arquivo, Sair: se a cadeia tiver alterações não salvas, o Namplivi pergunta antes se deve salvá-las.%n%nFechar o Namplivi e instalar?
pt_BR.RunningAskUninstall=O Namplivi está em execução. Para desinstalá-lo, é preciso fechá-lo primeiro, como faz Arquivo, Sair: se a cadeia tiver alterações não salvas, o Namplivi pergunta antes se deve salvá-las.%n%nFechar o Namplivi e desinstalá-lo?
pt_BR.RunningDialog=O Namplivi não foi fechado: uma de suas caixas de diálogo aguarda uma resposta. Responda a ela, ou saia do Namplivi com Arquivo, Sair, e tente novamente.
pt_BR.RunningKept=O Namplivi não foi fechado: sua pergunta sobre as alterações não salvas foi cancelada. Saia do Namplivi com Arquivo, Sair, e tente novamente.
pt_BR.RunningNotClosed=Não foi possível fechar o Namplivi. Saia dele com Arquivo, Sair, e tente novamente.
pt_BR.RuntimeTitle=O runtime do Visual C++ da Microsoft
pt_BR.RuntimeDownloading=O Namplivi precisa de um runtime recente do Visual C++ da Microsoft, que este computador não tem. O instalador está baixando o runtime da Microsoft.
pt_BR.RuntimeInstalling=O instalador está instalando o runtime do Visual C++ da Microsoft.
pt_BR.RuntimeNotDownloaded=O Namplivi precisa de um runtime recente do Visual C++ da Microsoft, que este computador não tem, e o instalador não conseguiu baixá-lo da Microsoft.%n%n%1%n%nNada foi instalado. Com este computador conectado à Internet, a instalação pode ser iniciada de novo.
pt_BR.RuntimeRefused=O arquivo recebido para o runtime do Visual C++ da Microsoft não está assinado pela Microsoft. O instalador o excluiu sem executá-lo.%n%nNada foi instalado.
pt_BR.RuntimeFailed=A instalação do runtime do Visual C++ da Microsoft falhou, com o código %2. %1%n%nNada foi instalado.
pt_BR.EraseTheUsersFiles=Apagar também as configurações do Namplivi e as taxas de amostragem aceitas para modelos?%n%nSim as apaga. Não as mantém para uma próxima instalação do Namplivi. Seus arquivos em Documentos\Namplivi são mantidos nos dois casos.
pt_BR.NoAVX2=Este processador não oferece suporte às instruções AVX2 de que o Namplivi precisa. O Namplivi não pode ser executado neste computador.

; Japanese
ja.RunningAskInstall=Namplivi が実行中です。インストールするには、「ファイル」、「終了」と同じように Namplivi を閉じる必要があります。チェーンに保存されていない変更がある場合は、Namplivi が先に保存するかどうかを確認します。%n%nNamplivi を閉じてインストールしますか?
ja.RunningAskUninstall=Namplivi が実行中です。アンインストールするには、先に「ファイル」、「終了」と同じように Namplivi を閉じる必要があります。チェーンに保存されていない変更がある場合は、Namplivi が先に保存するかどうかを確認します。%n%nNamplivi を閉じてアンインストールしますか?
ja.RunningDialog=Namplivi は閉じられませんでした。Namplivi のダイアログが応答を待っています。ダイアログに応答するか、「ファイル」、「終了」で Namplivi を終了してから、もう一度お試しください。
ja.RunningKept=Namplivi は閉じられませんでした。保存されていない変更についての確認がキャンセルされました。「ファイル」、「終了」で Namplivi を終了してから、もう一度お試しください。
ja.RunningNotClosed=Namplivi を閉じられませんでした。「ファイル」、「終了」で Namplivi を終了してから、もう一度お試しください。
ja.RuntimeTitle=Microsoft の Visual C++ ランタイム
ja.RuntimeDownloading=Namplivi には Microsoft の新しい Visual C++ ランタイムが必要ですが、このコンピューターにはありません。インストーラーが Microsoft からダウンロードしています。
ja.RuntimeInstalling=インストーラーが Microsoft の Visual C++ ランタイムをインストールしています。
ja.RuntimeNotDownloaded=Namplivi には Microsoft の新しい Visual C++ ランタイムが必要ですが、このコンピューターにはなく、インストーラーは Microsoft からダウンロードできませんでした。%n%n%1%n%n何もインストールされていません。このコンピューターをインターネットに接続すると、インストールをやり直せます。
ja.RuntimeRefused=Microsoft の Visual C++ ランタイムとして受け取ったファイルは、Microsoft の署名がありません。インストーラーは実行せずに削除しました。%n%n何もインストールされていません。
ja.RuntimeFailed=Microsoft の Visual C++ ランタイムのインストールに失敗しました (コード %2)。%1%n%n何もインストールされていません。
ja.EraseTheUsersFiles=Namplivi の設定と、モデルに対して承認したサンプルレートも削除しますか?%n%n「はい」で削除します。「いいえ」で、次に Namplivi をインストールするときのために保持します。「ドキュメント\Namplivi」のファイルはどちらの場合も保持されます。
ja.NoAVX2=このプロセッサーは、Namplivi に必要な AVX2 命令に対応していません。Namplivi はこのコンピューターでは動作しません。

[Files]
Source: "{#Release}\namplivi.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\NampliviEngine.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Release}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
; The licence texts and copyright notices of what Namplivi is built with.
Source: "{#Release}\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion
; The plugin, in the VST3 folder every host scans, with the licence texts inside its bundle.
Source: "{#Release}\Namplivi.vst3\*"; DestDir: "{commoncf64}\VST3\Namplivi.vst3"; Flags: ignoreversion recursesubdirs createallsubdirs

[Registry]
; Where the plugin's edit button finds the application: the plugin reads this value of the account
; it runs in, the account that installs.
Root: HKCU; Subkey: "Software\Namplivi"; ValueType: string; ValueName: "ApplicationPath"; ValueData: "{app}\namplivi.exe"; Flags: uninsdeletevalue uninsdeletekeyifempty

[Tasks]
; The desktop shortcut, ticked unless the user unticks it, under Inno Setup's own texts. An update
; finds what the installation before it chose.
Name: "desktopicon"; Description: "{code:DesktopShortcutText}"; GroupDescription: "{cm:AdditionalIcons}"

[Icons]
; In the Start menu itself, with no folder of its own, and on the desktop when its task is chosen.
Name: "{autoprograms}\Namplivi"; Filename: "{app}\namplivi.exe"
Name: "{autodesktop}\Namplivi"; Filename: "{app}\namplivi.exe"; Tasks: desktopicon

[Run]
; The final box, ticked. Namplivi starts with the rights of whoever started Setup, never Setup's own
; (runasoriginaluser, which postinstall implies). A silent installation starts nothing.
Filename: "{app}\namplivi.exe"; Description: "{cm:LaunchProgram,Namplivi}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; What Namplivi and its plugin write again by themselves, in the data folder of the account that
; uninstalls: the diagnostic logs, the installation log, the channel's discovery file, the plugin's
; cache. The settings and the agreed sample rates go only when the user answers yes to the question
; of [Code]; otherwise they stay, and the folder with them. Documents\Namplivi is never touched.
Type: files; Name: "{localappdata}\Namplivi\namplivi.log"
Type: files; Name: "{localappdata}\Namplivi\namplivi.previous.log"
Type: files; Name: "{localappdata}\Namplivi\setup.log"
Type: files; Name: "{localappdata}\Namplivi\channel.json"
Type: files; Name: "{localappdata}\Namplivi\channel.tmp"
Type: filesandordirs; Name: "{localappdata}\Namplivi\Plugin cache"
Type: dirifempty; Name: "{localappdata}\Namplivi"

[Code]
// Each part below adds its own procedures, bound to Setup's events by an `event` attribute, so
// that no part edits another's.

const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#AppId}_is1';
  // What a Namplivi on the default channel holds, in its user's session, for as long as it runs
  // (namplivi_core::launch::INSTANCE_MUTEX).
  InstanceMutex = 'Local\Namplivi';
  // Given to namplivi.exe, it opens no window: it asks the Namplivi that runs to close as its Quit
  // does, waits for the end of its process, and ends with one of the codes below
  // (namplivi_core::launch::QUIT_*).
  QuitOption = '--quit';
  QuitDone = 0;
  QuitDialogOpen = 2;
  QuitKept = 3;
  // The Visual C++ runtime Namplivi wants at least: the redistributable of the Build Tools that
  // compile it, the version of its libraries.
  RuntimeWanted = '14.52.37029.0';
  // Microsoft's permanent link to the latest redistributable of the 14 line, for x64.
  RuntimeAddress = 'https://aka.ms/vc14/vc_redist.x64.exe';
  // Where the redistributable says it is installed, in the registry of 64-bit programs.
  RuntimeKey = 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64';
  RuntimeFile = 'vc_redist.x64.exe';
  // How long each step of the runtime's page shows at least, so that a screen reader says it.
  RuntimeStepShownMs = 4000;

// ---- The desktop shortcut ----

// Inno Setup's own text for the box of the desktop shortcut, without the mark of its Alt letter.
// The list of the page gives a screen reader the mark itself, which NVDA says as a word in the
// middle of the box's name; Space ticks the box, the one control of the page. Japanese writes the
// letter apart, between brackets, which go with it.
function DesktopShortcutText(Param: String): String;
var
  Letter: Integer;
begin
  Result := CustomMessage('CreateDesktopIcon');
  Letter := Pos('(&', Result);
  if (Letter > 0) and (Copy(Result, Letter + 3, 1) = ')') then
    Delete(Result, Letter, 4)
  else
    StringChangeEx(Result, '&', '', True);
end;

// ---- Namplivi's files ----

// The names of the files [Files] puts in the program's folder, the uninstaller's own aside. A file
// added to [Files] is added here, or it stays behind in a folder Namplivi leaves, and an
// uninstallation that could not remove it says all is removed.
function NamplivisFiles: TArrayOfString;
begin
  SetArrayLength(Result, 4);
  Result[0] := 'namplivi.exe';
  Result[1] := 'NampliviEngine.dll';
  Result[2] := 'LICENSE';
  Result[3] := 'THIRD-PARTY-LICENSES.txt';
end;

// Whether a file of NamplivisFiles is in Folder, a path that ends with its backslash.
function AFileOfNampliviIsIn(const Folder: String): Boolean;
var
  Names: TArrayOfString;
  I: Integer;
begin
  Result := False;
  Names := NamplivisFiles;
  for I := 0 to GetArrayLength(Names) - 1 do
    if FileExists(Folder + Names[I]) then
      Result := True;
end;

// ---- The uninstallation ----

// Windows's settings ask before they uninstall. The uninstaller they start drops its own
// confirmation: /SILENT keeps its progress window, its error messages and the code's questions
// below, and the code below says its end. Setup writes the entry just before this step.
<event('CurStepChanged')>
procedure UninstallWithoutItsConfirmation(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    RegWriteStringValue(HKLM, UninstallKey, 'UninstallString',
      '"' + ExpandConstant('{uninstallexe}') + '" /SILENT');
end;

// Whether the uninstaller was started with /VERYSILENT, which Setup tells apart from /SILENT to no
// script: its second phase is given the command line of the first.
function StartedVerySilent: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/VERYSILENT') = 0 then
      Result := True;
end;

// /SILENT, as Windows's settings run the uninstaller, also drops the uninstaller's own message that
// it is over: it comes here, with its text and in its language, once the uninstallation has run. A
// file of Namplivi's the uninstaller could not delete, one another program holds open, stays in the
// folder: the message is then the uninstaller's own for an uninstallation that left elements
// behind, followed by the folder that holds them. A very silent run and suppressed message boxes
// show none, and a refused or failed uninstallation never gets here.
<event('CurUninstallStepChanged')>
procedure SayTheUninstallationIsOver(CurUninstallStep: TUninstallStep);
var
  Folder, Text: String;
begin
  if (CurUninstallStep <> usDone) or not UninstallSilent or StartedVerySilent then
    Exit;
  Folder := ExpandConstant('{app}');
  if AFileOfNampliviIsIn(AddBackslash(Folder)) then
  begin
    Log('A file of Namplivi stays in ' + Folder + '.');
    Text := FmtMessage(SetupMessage(msgUninstalledMost), ['Namplivi']) + #13#10#13#10 + Folder;
  end
  else
    Text := FmtMessage(SetupMessage(msgUninstalledAll), ['Namplivi']);
  SuppressibleMsgBox(Text, mbInformation, MB_OK, IDOK);
end;

// ---- The user's files ----

// What Namplivi keeps of its user in the data folder, by the names Namplivi gives them: the
// settings, and the sample rates the user agreed to for models whose rate is unknown. The chains,
// models and impulse responses live elsewhere, where the user saved them, and are never touched.
function UsersFiles: TArrayOfString;
begin
  SetArrayLength(Result, 2);
  Result[0] := 'settings.txt';
  Result[1] := 'consents.txt';
end;

// Erases the user's files from the data folder of the account that uninstalls. [UninstallDelete]
// then removes the folder if nothing else is left in it.
procedure EraseTheUsersFiles;
var
  Folder: String;
  Names: TArrayOfString;
  I: Integer;
begin
  Folder := ExpandConstant('{localappdata}\Namplivi\');
  Names := UsersFiles;
  for I := 0 to GetArrayLength(Names) - 1 do
    DeleteFile(Folder + Names[I]);
  Log('The user''s files are erased.');
end;

// Whether the user's files go is asked as the uninstallation begins, its own confirmation passed,
// No the default: a hasty Enter loses nothing. Windows's settings run the uninstaller with /SILENT,
// which shows its boxes: the question is asked there too, or it would never be. /VERYSILENT asks
// nothing, and suppressed message boxes answer the default: both keep the files.
<event('CurUninstallStepChanged')>
procedure AskWhetherTheUsersFilesGo(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  if not StartedVerySilent and
    (SuppressibleMsgBox(CustomMessage('EraseTheUsersFiles'), mbConfirmation,
      MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then
    EraseTheUsersFiles
  else
    Log('The user''s files stay.');
end;

// ---- A folder changed ----

// The folder of the installation before this one, and the uninstaller its entry in Windows's
// settings names, read before Setup writes the new entry.
var
  FolderBefore, UninstallerBefore: String;

// The program between the two first quotes of a command line, or '' when it does not start with
// a quoted program.
function QuotedProgram(const Line: String): String;
var
  Rest: String;
  Closing: Integer;
begin
  Result := '';
  if Copy(Line, 1, 1) <> '"' then
    Exit;
  Rest := Copy(Line, 2, Length(Line) - 1);
  Closing := Pos('"', Rest);
  if Closing > 1 then
    Result := Copy(Rest, 1, Closing - 1);
end;

// Given another folder over an installation, Setup installs there and leaves the folder before as
// it was: a Namplivi that still starts, and its uninstaller. Once the new folder is installed, the
// files Setup put in the folder before go, and the folder too when nothing else is left in it.
<event('CurStepChanged')>
procedure LeaveNoNampliviBehind(CurStep: TSetupStep);
var
  Before, Line: String;
  Names: TArrayOfString;
  I: Integer;
begin
  if CurStep = ssInstall then
  begin
    if not RegQueryStringValue(HKLM, UninstallKey, 'Inno Setup: App Path', FolderBefore) then
      FolderBefore := '';
    if not RegQueryStringValue(HKLM, UninstallKey, 'UninstallString', Line) then
      Line := '';
    UninstallerBefore := QuotedProgram(Line);
    Exit;
  end;
  if (CurStep <> ssPostInstall) or (FolderBefore = '') or
    (CompareText(AddBackslash(FolderBefore), AddBackslash(ExpandConstant('{app}'))) = 0) then
    Exit;
  Log('The installation moved from ' + FolderBefore + ': Namplivi leaves that folder.');
  Before := AddBackslash(FolderBefore);
  Names := NamplivisFiles;
  for I := 0 to GetArrayLength(Names) - 1 do
    DeleteFile(Before + Names[I]);
  // The uninstaller Namplivi's entry names, never one found by its pattern: another program
  // installed in the same folder can have an uninstaller numbered next to Namplivi's.
  if (UninstallerBefore <> '') and
    (CompareText(ExtractFilePath(UninstallerBefore), Before) = 0) then
  begin
    DeleteFile(UninstallerBefore);
    DeleteFile(ChangeFileExt(UninstallerBefore, '.dat'));
    DeleteFile(ChangeFileExt(UninstallerBefore, '.msg'));
  end;
  RemoveDir(FolderBefore);
end;

// ---- The Visual C++ runtime ----

// namplivi.exe does not start without the Visual C++ runtime, and cannot say so itself. So Setup
// looks for the runtime before it copies any file. When it is missing, or older than
// RuntimeWanted, Setup downloads Microsoft's redistributable into its own temporary folder, which
// only administrators write to, checks there that Microsoft signed it, and runs it silently.
// Without it nothing is installed. The installer holds no file of Microsoft's.
//
// /RuntimeFrom=<file> names a file to copy in place of the download, for a machine without the
// Internet. The copy goes through the same check: only a file Microsoft signed is run.
//
// Setup is a 32-bit program: for Windows's functions below, a pointer is a Cardinal.

type
  TRuntimeGuid = record
    D1: Cardinal;
    D2: Word;
    D3: Word;
    D4: array [0..7] of Byte;
  end;
  // WINTRUST_FILE_INFO: a string of the script is a pointer to its characters.
  TRuntimeTrustedFile = record
    Size: Cardinal;
    Path: String;
    FileHandle: Cardinal;
    KnownSubject: Cardinal;
  end;
  // WINTRUST_DATA.
  TRuntimeTrustData = record
    Size: Cardinal;
    PolicyCallbackData: Cardinal;
    SIPClientData: Cardinal;
    UIChoice: Cardinal;
    RevocationChecks: Cardinal;
    UnionChoice: Cardinal;
    TrustedFile: Cardinal;
    StateAction: Cardinal;
    StateData: Cardinal;
    URLReference: Cardinal;
    ProvFlags: Cardinal;
    UIContext: Cardinal;
    SignatureSettings: Cardinal;
  end;
  // CERT_CHAIN_POLICY_PARA and CERT_CHAIN_POLICY_STATUS.
  TRuntimePolicyParameters = record
    Size: Cardinal;
    Flags: Cardinal;
    Extra: Cardinal;
  end;
  TRuntimePolicyStatus = record
    Size: Cardinal;
    Error: Cardinal;
    ChainIndex: Integer;
    ElementIndex: Integer;
    Extra: Cardinal;
  end;

function RuntimeVerifyTrust(Window: Integer; var Action: TRuntimeGuid;
  var Data: TRuntimeTrustData): Integer;
  external 'WinVerifyTrust@wintrust.dll stdcall';
function RuntimeProviderData(StateData: Cardinal): Cardinal;
  external 'WTHelperProvDataFromStateData@wintrust.dll stdcall';
function RuntimeSigner(ProviderData, Signer, CounterSigner, CounterIndex: Cardinal): Cardinal;
  external 'WTHelperGetProvSignerFromChain@wintrust.dll stdcall';
function RuntimeSignersCertificate(Signer, Index: Cardinal): Cardinal;
  external 'WTHelperGetProvCertFromChain@wintrust.dll stdcall';
function RuntimeCertificateName(Certificate, NameType, Flags: Cardinal; Attribute: AnsiString;
  Name: String; Size: Cardinal): Cardinal;
  external 'CertGetNameStringW@crypt32.dll stdcall';
function RuntimeChainPolicy(Policy, Chain: Cardinal; var Parameters: TRuntimePolicyParameters;
  var Status: TRuntimePolicyStatus): BOOL;
  external 'CertVerifyCertificateChainPolicy@crypt32.dll stdcall';
function RuntimeAllocate(Flags, Bytes: Cardinal): Cardinal;
  external 'LocalAlloc@kernel32.dll stdcall';
function RuntimeRelease(Memory: Cardinal): Cardinal;
  external 'LocalFree@kernel32.dll stdcall';
procedure RuntimeWriteTrustedFile(Destination: Cardinal; var Source: TRuntimeTrustedFile;
  Bytes: Cardinal);
  external 'RtlMoveMemory@kernel32.dll stdcall';
procedure RuntimeReadPointer(var Destination: Cardinal; Source, Bytes: Cardinal);
  external 'RtlMoveMemory@kernel32.dll stdcall';

type
  // STARTUPINFOW and PROCESS_INFORMATION.
  TRuntimeStartup = record
    Size, Reserved, Desktop, Title, X, Y, XSize, YSize, XCountChars, YCountChars,
      FillAttribute, Flags: Cardinal;
    ShowWindow, Reserved2Size: Word;
    Reserved2, StandardInput, StandardOutput, StandardError: Cardinal;
  end;
  TRuntimeProcess = record
    Process, Thread, ProcessId, ThreadId: Cardinal;
  end;

function RuntimeStartProcess(Application: Cardinal; CommandLine: String; ProcessAttributes,
  ThreadAttributes: Cardinal; InheritHandles: BOOL; CreationFlags, Environment,
  CurrentDirectory: Cardinal; var Startup: TRuntimeStartup;
  var Started: TRuntimeProcess): BOOL;
  external 'CreateProcessW@kernel32.dll stdcall';
function RuntimeWaitFor(Handle, Milliseconds: Cardinal): Cardinal;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function RuntimeExitCode(Process: Cardinal; var Code: Cardinal): BOOL;
  external 'GetExitCodeProcess@kernel32.dll stdcall';
function RuntimeCloseHandle(Handle: Cardinal): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';
function RuntimeTicks: Cardinal;
  external 'GetTickCount@kernel32.dll stdcall';

var
  RuntimePage: TDownloadWizardPage;
  RuntimeDownloadingText, RuntimeInstallingText: TNewEdit;

// Whether the signature Windows has just found valid is Microsoft Corporation's: the signer's
// organisation, and a chain that ends at a root of Microsoft's own, which no other publisher's
// certificate does whatever name it bears.
function RuntimeSignerIsMicrosoft(StateData: Cardinal): Boolean;
var
  Provider, Signer, Entry, Certificate, Chain, Count: Cardinal;
  Organisation: String;
  Parameters: TRuntimePolicyParameters;
  Status: TRuntimePolicyStatus;
begin
  Result := False;
  Provider := RuntimeProviderData(StateData);
  if Provider = 0 then
    Exit;
  Signer := RuntimeSigner(Provider, 0, 0, 0);
  if Signer = 0 then
    Exit;
  Entry := RuntimeSignersCertificate(Signer, 0);
  if Entry = 0 then
    Exit;
  // CRYPT_PROVIDER_CERT: its size, then the certificate.
  RuntimeReadPointer(Certificate, Entry + 4, 4);
  // CRYPT_PROVIDER_SGNR: the chain Windows built is its tenth field, at 40 in a 32-bit program.
  RuntimeReadPointer(Chain, Signer + 40, 4);
  if (Certificate = 0) or (Chain = 0) then
    Exit;
  // CERT_NAME_ATTR_TYPE, the organisation's attribute.
  Organisation := StringOfChar(' ', 256);
  Count := RuntimeCertificateName(Certificate, 3, 0, '2.5.4.10', Organisation, 256);
  if Count = 0 then
    Exit;
  Organisation := Copy(Organisation, 1, Count - 1);
  // CERT_CHAIN_POLICY_MICROSOFT_ROOT, the root of Microsoft's applications included: the one its
  // redistributables chain to.
  Parameters.Size := 12;
  Parameters.Flags := $20000;
  Parameters.Extra := 0;
  Status.Size := 20;
  Status.Error := 0;
  Status.ChainIndex := 0;
  Status.ElementIndex := 0;
  Status.Extra := 0;
  if not RuntimeChainPolicy(7, Chain, Parameters, Status) then
    Status.Error := 1;
  Log(Format('runtime: signed by "%s", the chain''s root answers %x', [Organisation, Status.Error]));
  Result := (Organisation = 'Microsoft Corporation') and (Status.Error = 0);
end;

// Whether Windows finds on the file a valid signature, its chain included, of Microsoft
// Corporation.
function RuntimeIsSignedByMicrosoft(const Path: String): Boolean;
var
  Action: TRuntimeGuid;
  TrustedFile: TRuntimeTrustedFile;
  Data: TRuntimeTrustData;
  Trust: Integer;
begin
  Result := False;
  // WINTRUST_ACTION_GENERIC_VERIFY_V2.
  Action.D1 := $00AAC56B;
  Action.D2 := $CD44;
  Action.D3 := $11D0;
  Action.D4[0] := $8C;
  Action.D4[1] := $C2;
  Action.D4[2] := $00;
  Action.D4[3] := $C0;
  Action.D4[4] := $4F;
  Action.D4[5] := $C2;
  Action.D4[6] := $95;
  Action.D4[7] := $EE;
  TrustedFile.Size := 16;
  TrustedFile.Path := Path;
  TrustedFile.FileHandle := 0;
  TrustedFile.KnownSubject := 0;
  Data.Size := 52;
  Data.PolicyCallbackData := 0;
  Data.SIPClientData := 0;
  // No window of Windows's own, the whole chain checked for revocation but its root, the file
  // named by its path, and the state kept to read the signer.
  Data.UIChoice := 2;
  Data.RevocationChecks := 1;
  Data.UnionChoice := 1;
  Data.StateAction := 1;
  Data.StateData := 0;
  Data.URLReference := 0;
  Data.ProvFlags := $80;
  Data.UIContext := 0;
  Data.SignatureSettings := 0;
  Data.TrustedFile := RuntimeAllocate($40, 16);
  if Data.TrustedFile = 0 then
    Exit;
  try
    RuntimeWriteTrustedFile(Data.TrustedFile, TrustedFile, 16);
    Trust := RuntimeVerifyTrust(-1, Action, Data);
    Log(Format('runtime: Windows answers %x for the signature of %s', [Trust, Path]));
    if Trust = 0 then
      Result := RuntimeSignerIsMicrosoft(Data.StateData);
  finally
    // The state and the memory are given back whatever Windows answered, and whatever failed.
    Data.StateAction := 2;
    RuntimeVerifyTrust(-1, Action, Data);
    RuntimeRelease(Data.TrustedFile);
  end;
end;

// Whether the runtime is there and recent enough: listed by its redistributable at RuntimeWanted or
// later, and the four libraries Namplivi loads in Windows's folder. A redistributable that waits
// for a restart to replace libraries in use lists its version at once.
function RuntimeIsThere: Boolean;
var
  Installed, Major, Minor, Build, Revision: Cardinal;
  Wanted: Int64;
  Redirected: Boolean;
begin
  Result := False;
  if not StrToVersion(RuntimeWanted, Wanted) then
    RaiseException('RuntimeWanted is not a version');
  if not (RegQueryDWordValue(HKLM64, RuntimeKey, 'Installed', Installed)
    and RegQueryDWordValue(HKLM64, RuntimeKey, 'Major', Major)
    and RegQueryDWordValue(HKLM64, RuntimeKey, 'Minor', Minor)
    and RegQueryDWordValue(HKLM64, RuntimeKey, 'Bld', Build)
    and RegQueryDWordValue(HKLM64, RuntimeKey, 'Rbld', Revision)) or (Installed <> 1) then
  begin
    Log('runtime: none is listed');
    Exit;
  end;
  Log(Format('runtime: %d.%d.%d.%d is listed, %s is wanted', [Major, Minor, Build, Revision,
    RuntimeWanted]));
  if ComparePackedVersion(PackVersionComponents(Major, Minor, Build, Revision), Wanted) < 0 then
    Exit;
  // The folder of 64-bit libraries, which a 32-bit program is otherwise sent away from.
  Redirected := EnableFsRedirection(False);
  try
    Result := FileExists(ExpandConstant('{sys}\MSVCP140.dll'))
      and FileExists(ExpandConstant('{sys}\MSVCP140_ATOMIC_WAIT.dll'))
      and FileExists(ExpandConstant('{sys}\VCRUNTIME140.dll'))
      and FileExists(ExpandConstant('{sys}\VCRUNTIME140_1.dll'));
  finally
    EnableFsRedirection(Redirected);
  end;
  if not Result then
    Log('runtime: listed, but a library of it is missing');
end;

<event('InitializeWizard')>
procedure RuntimeMakeItsPage;
var
  Heading: TNewStaticText;
  Top: Integer;
begin
  RuntimePage := CreateDownloadPage(CustomMessage('RuntimeTitle'),
    CustomMessage('RuntimeDownloading'), nil);
  RuntimePage.ShowBaseNameInsteadOfUrl := True;
  // A screen reader says of Setup's page only the control that has the focus: its heading and its
  // labels, never. A read-only field of one line is read whole with its label, as its name, by JAWS
  // and NVDA; a field of several lines only by its first line, or not at all, and a text changed in
  // a field that keeps the focus, or on its button, is not said under JAWS. So the page's title
  // names a field that holds its text, and each step has a field of its own, which takes the focus
  // as the step begins.
  //
  // Windows names a field after the label just above it among their parent's windows, and each
  // control put on the page comes above those put before it: the title goes on after the field it
  // names. Put before it, the field has no name.
  Top := RuntimePage.AbortButton.Top + RuntimePage.AbortButton.Height + ScaleY(16);
  RuntimeDownloadingText := TNewEdit.Create(RuntimePage);
  RuntimeDownloadingText.Parent := RuntimePage.Surface;
  Heading := TNewStaticText.Create(RuntimePage);
  Heading.Parent := RuntimePage.Surface;
  Heading.Top := Top;
  Heading.Caption := CustomMessage('RuntimeTitle');
  RuntimeInstallingText := TNewEdit.Create(RuntimePage);
  RuntimeInstallingText.Parent := RuntimePage.Surface;
  RuntimeDownloadingText.Text := CustomMessage('RuntimeDownloading');
  RuntimeInstallingText.Text := CustomMessage('RuntimeInstalling');
  RuntimeDownloadingText.Top := Top + Heading.Height + ScaleY(4);
  RuntimeInstallingText.Top := RuntimeDownloadingText.Top;
  RuntimeDownloadingText.Width := RuntimePage.SurfaceWidth;
  RuntimeInstallingText.Width := RuntimePage.SurfaceWidth;
  RuntimeDownloadingText.ReadOnly := True;
  RuntimeInstallingText.ReadOnly := True;
end;

var
  RuntimeStepBegan: Cardinal;

// Keeps the step that has the focus on the page until it has shown for RuntimeStepShownMs, Setup's
// messages let through meanwhile. A screen reader asks about the control that has just taken the
// focus over a second later, or more: a step gone by then is said as "unknown", or not at all. A
// file given by /RuntimeFrom comes at once, and a fast computer installs the runtime in a second;
// a download or an installation that lasts adds nothing here.
procedure RuntimeLetTheStepBeRead;
begin
  while RuntimeTicks - RuntimeStepBegan < RuntimeStepShownMs do
  begin
    Sleep(50);
    RuntimePage.SetProgress(0, 0);
  end;
end;

// The page as it opens, the download's text in its field, which has the focus: the button that
// stops the download comes after it, by Tab.
procedure RuntimeShowItsPage;
begin
  RuntimeInstallingText.Visible := False;
  RuntimeDownloadingText.Visible := True;
  RuntimePage.AbortButton.Visible := True;
  RuntimePage.Show;
  WizardForm.ActiveControl := RuntimeDownloadingText;
  RuntimeStepBegan := RuntimeTicks;
  Log('runtime: the page shows');
end;

// The page while the redistributable runs, once the download's step has been read: the
// installation's text, in the field that now has the focus. Nothing is downloaded any more, so the
// button that would stop it goes.
procedure RuntimeSayItInstalls;
begin
  RuntimeLetTheStepBeRead;
  RuntimeInstallingText.Visible := True;
  WizardForm.ActiveControl := RuntimeInstallingText;
  RuntimeDownloadingText.Visible := False;
  RuntimePage.AbortButton.Visible := False;
  RuntimePage.SetText(CustomMessage('RuntimeInstalling'), '');
  RuntimeStepBegan := RuntimeTicks;
  Log('runtime: the page says it installs');
end;

// Runs the redistributable silently and waits for it: whether it started, and its exit code. Setup's
// Exec disables Setup's window while it waits, and a screen reader then says nothing of the page:
// here the window stays as it is, and the page keeps answering a screen reader while it shows.
function RuntimeRun(const Redistributable: String; var Code: Integer): Boolean;
var
  Startup: TRuntimeStartup;
  Started: TRuntimeProcess;
  Ended: Cardinal;
begin
  // STARTUPINFOW's size for a 32-bit program.
  Startup.Size := 68;
  // STARTF_USESHOWWINDOW: the redistributable shows no window of its own.
  Startup.Flags := 1;
  Startup.ShowWindow := SW_HIDE;
  Result := RuntimeStartProcess(0, '"' + Redistributable + '" /install /quiet /norestart', 0, 0,
    False, 0, 0, 0, Startup, Started);
  if not Result then
  begin
    Code := DLLGetLastError;
    Exit;
  end;
  // WAIT_TIMEOUT. The page's progress, a marquee, lets Setup's messages through when it shows.
  while RuntimeWaitFor(Started.Process, 50) = 258 do
    RuntimePage.SetProgress(0, 0);
  RuntimeExitCode(Started.Process, Ended);
  Code := Ended;
  RuntimeCloseHandle(Started.Thread);
  RuntimeCloseHandle(Started.Process);
end;

// Puts the redistributable in Setup's temporary folder: the given file's copy, or the download,
// with its page unless Setup is silent. Gives why it did not come, or nothing.
function RuntimeFetch(const Redistributable: String): String;
var
  Given: String;
  Step: Integer;
begin
  Result := '';
  Given := ExpandConstant('{param:RuntimeFrom}');
  try
    if Given <> '' then
    begin
      Log('runtime: copied from ' + Given);
      if not CopyFile(Given, Redistributable, False) then
        RaiseException('/RuntimeFrom: ' + Given);
    end
    else if WizardSilent then
      DownloadTemporaryFile(RuntimeAddress, RuntimeFile, '', nil)
    else
    begin
      RuntimePage.Clear;
      RuntimePage.Add(RuntimeAddress, RuntimeFile, '');
      RuntimePage.Download;
    end;
  except
    Result := GetExceptionMessage;
    Log('runtime: not fetched: ' + Result);
    // Setup's download says its own steps in English before Windows's code and Windows's text
    // for it, in Windows's language: `...: (12007) <text>`. Only these are shown.
    Step := Pos(': (', Result);
    while Step > 0 do
    begin
      Result := Copy(Result, Step + 2, Length(Result));
      Step := Pos(': (', Result);
    end;
    Result := AddPeriod(Result);
  end;
end;

// Brings the runtime when it is missing, and gives why it did not come, or nothing. A restart the
// redistributable asks for is a success, and Setup asks for none: the runtime is listed, and
// Windows replaces at its next start the libraries a program was using.
function RuntimeBring: String;
var
  Redistributable, Cause: String;
  Code: Integer;
begin
  Result := '';
  if RuntimeIsThere then
  begin
    Log('runtime: there, nothing is downloaded');
    Exit;
  end;
  Redistributable := ExpandConstant('{tmp}\' + RuntimeFile);
  if not WizardSilent then
    RuntimeShowItsPage;
  try
    Cause := RuntimeFetch(Redistributable);
    if Cause <> '' then
      Result := FmtMessage(CustomMessage('RuntimeNotDownloaded'), [Cause])
    else if not RuntimeIsSignedByMicrosoft(Redistributable) then
    begin
      if DeleteFile(Redistributable) then
        Log('runtime: refused and deleted, never run: ' + Redistributable)
      else
        Log('runtime: refused, never run, and not deleted: ' + Redistributable);
      Result := CustomMessage('RuntimeRefused');
    end
    else
    begin
      if not WizardSilent then
        RuntimeSayItInstalls;
      Log('runtime: running ' + Redistributable);
      if not RuntimeRun(Redistributable, Code) then
        Log('runtime: the redistributable did not start')
      else
        Log(Format('runtime: the redistributable ended with code %d', [Code]));
      // 3010: installed, a restart asked for.
      if (Code <> 0) and (Code <> 3010) then
        Result := FmtMessage(CustomMessage('RuntimeFailed'), [SysErrorMessage(Code), IntToStr(Code)])
      else if not WizardSilent then
        RuntimeLetTheStepBeRead;
      DeleteFile(Redistributable);
    end;
  finally
    if not WizardSilent then
      RuntimePage.Hide;
  end;
  // A screen reader says of Setup's page of the failure only the button that has the focus: the
  // text is said in a message box, which is read whole.
  if (Result <> '') and not WizardSilent then
    MsgBox(Result, mbError, MB_OK);
end;

// Before any file is copied. A text returned stops Setup before it installs anything, and Setup
// shows it: on its page, or in its own message box when it is silent.
<event('PrepareToInstall')>
function RuntimeBringIt(var NeedsRestart: Boolean): String;
begin
  Result := RuntimeBring;
end;

// ---- A running Namplivi ----

// Whether no Namplivi runs any more. One that runs is closed only once `Question` is answered yes,
// and by itself: `Executable`, a namplivi.exe, asks it to close as its own Quit does, which asks
// first about unsaved changes, and no process is ended from here. When Namplivi stays, a message
// says why. With message boxes suppressed the answer is yes and the reason goes to the log alone.
function NampliviNoLongerRuns(const Executable, Question: String): Boolean;
var
  Code: Integer;
  Reason: String;
begin
  Result := False;
  if SuppressibleMsgBox(Question, mbConfirmation, MB_YESNO, IDYES) <> IDYES then
  begin
    Log('A Namplivi runs, and its user keeps it.');
    Exit;
  end;
  if not Exec(Executable, QuitOption, '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Code := -1;
  Log(Format('Namplivi was asked to quit: code %d.', [Code]));
  if Code = QuitDone then
  begin
    Result := True;
    Exit;
  end;
  if Code = QuitDialogOpen then
    Reason := CustomMessage('RunningDialog')
  else if Code = QuitKept then
    Reason := CustomMessage('RunningKept')
  else
    Reason := CustomMessage('RunningNotClosed');
  SuppressibleMsgBox(Reason, mbError, MB_OK, IDOK);
end;

// Install, on the page of the confirmation: a Namplivi that runs is closed first, or the page
// stays. The runtime comes before that: when it cannot come nothing will be installed, so Namplivi
// is left running and the page stays, and the Namplivi that asks needs it to start. The Namplivi
// that asks is the one this installer carries, whatever is installed. A silent installation is
// Namplivi's own update, which Namplivi has left already: nothing is asked.
<event('NextButtonClick')>
function CloseNampliviBeforeInstalling(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID <> wpReady) or WizardSilent then
    Exit;
  if CheckForMutexes(InstanceMutex) then
  begin
    if RuntimeBring <> '' then
    begin
      Log('A Namplivi runs and the runtime did not come: Namplivi is not asked to quit.');
      Result := False;
      Exit;
    end;
    ExtractTemporaryFile('namplivi.exe');
    Result := NampliviNoLongerRuns(ExpandConstant('{tmp}\namplivi.exe'),
      CustomMessage('RunningAskInstall'));
  end;
end;

// Before the uninstaller removes anything: a Namplivi that runs is closed first, or nothing is
// uninstalled.
<event('InitializeUninstall')>
function CloseNampliviBeforeUninstalling: Boolean;
begin
  Result := True;
  if CheckForMutexes(InstanceMutex) then
    Result := NampliviNoLongerRuns(ExpandConstant('{app}\namplivi.exe'),
      CustomMessage('RunningAskUninstall'));
end;

// ---- The foreground of a silent installation ----

// A silent installation is started by a program that runs with no window, after Namplivi has
// ended: no process of the chain may take the foreground, which stays on the desktop. A message
// box Setup opens then comes behind it, and a screen reader says nothing of it. Each box is brought
// to the front once as it comes, Setup's thread joined for that moment to the input of the window
// that has the foreground, which lets Windows give it the foreground; a user who leaves the box is
// not pulled back.

function BoxForegroundWindow: HWND;
  external 'GetForegroundWindow@user32.dll stdcall';
function BoxSetForeground(Window: HWND): BOOL;
  external 'SetForegroundWindow@user32.dll stdcall';
function BoxBringToTop(Window: HWND): BOOL;
  external 'BringWindowToTop@user32.dll stdcall';
function BoxThreadOf(Window: HWND; ProcessId: Cardinal): Cardinal;
  external 'GetWindowThreadProcessId@user32.dll stdcall';
function BoxJoinInput(Thread, ToThread: Cardinal; Join: BOOL): BOOL;
  external 'AttachThreadInput@user32.dll stdcall';
function BoxThisThread: Cardinal;
  external 'GetCurrentThreadId@kernel32.dll stdcall';
function BoxEachWindow(Thread, Callback: Cardinal; Parameter: Integer): BOOL;
  external 'EnumThreadWindows@user32.dll stdcall';
// Its 0 or 1 read as a Boolean, which a condition joins where a BOOL is refused.
function BoxIsVisible(Window: HWND): Boolean;
  external 'IsWindowVisible@user32.dll stdcall';
function BoxClassName(Window: HWND; Name: String; Count: Integer): Integer;
  external 'GetClassNameW@user32.dll stdcall';
function BoxTimer(Window: HWND; Id, Milliseconds, Callback: Cardinal): Cardinal;
  external 'SetTimer@user32.dll stdcall';

const
  // The class of Windows's own dialogs, a message box among them.
  BoxClass = '#32770';
  // How often Setup's thread looks for a box behind, in milliseconds: its loop, and a message
  // box's own, run the timer.
  LookForABoxEvery = 250;

var
  // The last box brought to the front, never brought again.
  BroughtBox: HWND;
  // The callback that looks at each window of Setup's thread, made once.
  BoxLooker: Cardinal;

function BoxClassOf(Window: HWND): String;
var
  Name: String;
  Count: Integer;
begin
  Name := StringOfChar(' ', 64);
  Count := BoxClassName(Window, Name, 64);
  Result := Copy(Name, 1, Count);
end;

procedure BringToTheFront(Window: HWND);
var
  Ours, Theirs: Cardinal;
  Joined: Boolean;
begin
  Ours := BoxThisThread;
  Theirs := BoxThreadOf(BoxForegroundWindow, 0);
  Joined := (Theirs <> 0) and (Theirs <> Ours);
  if Joined then
    BoxJoinInput(Ours, Theirs, True);
  BoxBringToTop(Window);
  BoxSetForeground(Window);
  if Joined then
    BoxJoinInput(Ours, Theirs, False);
  if BoxForegroundWindow = Window then
    Log('A message box came behind: brought to the front.')
  else
    Log('A message box came behind: Windows kept it there.');
end;

// Called for each window of Setup's thread: a box that has not had the front gets it.
function BringABoxToTheFront(Window: HWND; Parameter: Integer): BOOL;
begin
  Result := True;
  if (Window <> BroughtBox) and BoxIsVisible(Window) and (BoxClassOf(Window) = BoxClass) then
  begin
    BroughtBox := Window;
    if BoxForegroundWindow <> Window then
      BringToTheFront(Window);
    Result := False;
  end;
end;

procedure LookForABox(Window: HWND; Message, Id, Time: Cardinal);
begin
  BoxEachWindow(BoxThisThread, BoxLooker, 0);
end;

<event('InitializeSetup')>
function BringBoxesToTheFrontWhenSilent: Boolean;
begin
  Result := True;
  if WizardSilent then
  begin
    BoxLooker := CreateCallback(@BringABoxToTheFront);
    BoxTimer(0, 0, LookForABoxEvery, CreateCallback(@LookForABox));
  end;
end;

// ---- The processor ----

// Every C++ part of Namplivi, the plugin's included, is compiled for AVX2: a processor without it is
// refused before any page, and nothing is installed. Setup's script is interpreted, so this check
// runs on any processor. /PretendNoAVX2 stands in for such a processor, for the tests.

const
  // PF_AVX2_INSTRUCTIONS_AVAILABLE.
  AVX2Feature = 40;

// Its 0 or 1 read as a Boolean, which `and` joins where a BOOL is refused.
function ProcessorHas(Feature: Cardinal): Boolean;
  external 'IsProcessorFeaturePresent@kernel32.dll stdcall';

function PretendsNoAVX2: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/PretendNoAVX2') = 0 then
      Result := True;
end;

<event('InitializeSetup')>
function RefuseAProcessorWithoutAVX2: Boolean;
begin
  Result := ProcessorHas(AVX2Feature) and not PretendsNoAVX2;
  if not Result then
  begin
    Log('Refused: this processor does not support AVX2. ' + CustomMessage('NoAVX2'));
    SuppressibleMsgBox(CustomMessage('NoAVX2'), mbError, MB_OK, IDOK);
  end;
end;
