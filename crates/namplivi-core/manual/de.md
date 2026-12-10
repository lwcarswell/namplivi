# Handbuch zu Namplivi

Namplivi ist ein Gitarren-Pedalboard auf der Grundlage von Neural Amp Modeler. Sie bedienen es vollständig über die Tastatur, mit einem Screenreader. Das letzte Kapitel nennt alle Tastenkombinationen.

## Bevor Sie beginnen

Namplivi benötigt Windows 11 in 64 Bit, auf einem Prozessor mit AVX2-Befehlen, einen ASIO-Treiber und einen Screenreader. Windows 10 sollte funktionieren, wurde aber nicht ausprobiert. Das Installationsprogramm laden Sie von der [Seite der Versionen](https://github.com/thyhellcat/namplivi/releases/latest) herunter.

## Die Not-Stummschaltung

Eine Rückkopplung oder ein Modell, das viel lauter ist als das vorherige, kann sehr laut aus Kopfhörern oder Lautsprechern kommen.

Strg+Umschalt+Leertaste schaltet den Ton sofort stumm, ohne Ausblenden, auch wenn Namplivi nicht den Fokus hat. Die Stummschaltung gilt für den lokalen Tab und für jede mit der Anwendung verbundene Instanz des Plugins.

Ein erneuter Druck bringt den Ton zurück. In den 1,5 Sekunden nach dem letzten Druck schaltet ein Druck nur stumm: Die Tastenwiederholung bringt den Ton nicht versehentlich zurück. F5 bringt den Ton ebenfalls zurück.

## Der erste Ton

1. Starten Sie Namplivi.
2. F4 öffnet die Audiokonfiguration. Wählen Sie den ASIO-Treiber, den Eingangskanal Ihrer Gitarre und das Ausgangsgerät, dann „Übernehmen“.
3. Strg+B öffnet das Dialogfeld „Block hinzufügen“. Der Typ NAM ist bereits gewählt. Wählen Sie „OK“.
4. Strg+M öffnet den NAM-Modellbrowser. Wählen Sie ein Modell, dann „Laden“.
5. F5 startet den Ton. Ein erneuter Druck auf F5 stoppt ihn.

Wenn nichts herauskommt, zeigt Strg+I den Audiostatus.

## Sich zurechtfinden

### Das Fenster

Das Hauptfenster enthält den Baum der Kette, den Einstellungsbereich des ausgewählten Elements, die Schaltfläche „Tastaturhilfe“ und die Tabs. Tab und Umschalt+Tab wechseln von einem zum anderen. Eingabe auf einem Block führt zu seinen Einstellungen, Esc führt zum Block zurück.

Alt öffnet die Menüleiste. Die Anwendungstaste oder Umschalt+F10 öffnet das Kontextmenü des ausgewählten Elements, mit drei Untermenüs: Block, Bearbeiten und Kette.

Ein Befehl, der dort, wo Sie sind, nicht wirken kann, ist in den Menüs ausgegraut. Seine Tastenkombination sagt, warum er ablehnt.

### Der Baum der Kette

Die Kette ist ein Baum. Die Blöcke liegen auf der ersten Ebene, und der Ton durchläuft sie von oben nach unten. Die Pfeiltasten bewegen sich durch die Kette; Nach-rechts und Nach-links klappen einen parallelen Abschnitt auf und zu.

Jeder Block hat ein Kontrollkästchen: aktiviert, spielt der Block; deaktiviert, lässt er den Ton unverändert durch. Leertaste aktiviert oder deaktiviert es. Abschnitte und Pfade haben ebenfalls ein Kontrollkästchen.

### F1

F1 funktioniert überall: im Hauptfenster und in jedem Dialogfeld.

Ein Druck spricht die Hilfe zum Element, das den Fokus hat: für einen Block seinen Typ und seine Tastenkombinationen; für eine Einstellung ihre Grenzen, ihre Einheit und die Tasten, die sie ändern; für eine Schaltfläche, was sie tut.

Zwei schnelle Drücke öffnen diese Hilfe in einem Fenster, gefolgt von der Liste aller Befehle, mit ihren Tastenkombinationen und der Angabe, ob sie dort, wo Sie sind, verfügbar sind. Esc schließt das Fenster.

### Die Suchpalette

Strg+Umschalt+P öffnet die Suchpalette. Tippen Sie einige Wörter: Sie findet die Befehle, deren Name oder Hilfe sie enthält. Alle Wörter müssen gefunden werden; Groß- und Kleinschreibung und Akzente spielen keine Rolle. Nach-unten oder Tab führt zu den Ergebnissen, Eingabe führt den gewählten Befehl aus, F1 spricht seine Hilfe, Esc schließt die Palette.

Ein erstes Zeichen ändert, wonach sie sucht:

- `@`: ein Block der Kette, den die Palette auswählt;
- `#`: eine Einstellung des ausgewählten Blocks, auf die die Palette den Fokus setzt;
- `?`: die Hilfe eines Befehls, ohne ihn auszuführen;
- `>` oder nichts: die Befehle.

### Die Ansagen und das Protokoll

Auf der Ebene Minimal, der anfänglichen, sagt Namplivi Fehlschläge, Audiostörungen und die Not-Stummschaltung an. Die Ebene Normal sagt außerdem das gewählte Modell oder die gewählte Impulsantwort an, das Öffnen und Speichern einer Kette, Rückgängig und Wiederherstellen, das Starten und Stoppen des Audios. Das Untermenü Optionen, Ebene der Ansagen wählt die Ebene.

Strg+J öffnet das Protokoll: die Liste der letzten 500 Ereignisse seit dem Start von Namplivi. Eingabe öffnet den Text eines Ereignisses. Esc führt dorthin zurück, wo Sie waren.

## Eine Kette aufbauen

### Einen Block hinzufügen

Strg+B öffnet das Dialogfeld „Block hinzufügen“. Wählen Sie den Typ, dann den Namen, der dem Typ folgt, solange Sie ihn nicht ändern. Der Block kommt nach dem ausgewählten Element, an das Ende des ausgewählten Pfads oder an das Ende der Kette, wenn nichts ausgewählt ist.

Jeder Effekt hat auch eine eigene direkte Tastenkombination, die dasselbe Dialogfeld mit bereits gewähltem Typ öffnet: Strg+Umschalt+O für einen Boost, Strg+Umschalt+D für ein Delay, Strg+Umschalt+R für einen Hall, Strg+Umschalt+C für einen Kompressor, Strg+Umschalt+G für ein Noise-Gate. „Faltung hinzufügen…“ im Menü Kette öffnet direkt den Impulsantwort-Browser.

### Umbenennen und verschieben

F2 benennt das ausgewählte Element um. Zwei benachbarte Elemente können nicht denselben Namen tragen. Ist ein Name schon vergeben, hängen Hinzufügen, Einfügen und Duplizieren „(2)“, „(3)“ an.

Alt+Nach-oben und Alt+Nach-unten verschieben das Element vor oder hinter seinen Nachbarn.

### Löschen, kopieren, einfügen

Entf löscht das ausgewählte Element, ohne Rückfrage: Strg+Z bringt es zurück. Der Fokus geht zum nächsten Element, sonst zum vorherigen, sonst zum übergeordneten.

Strg+X schneidet aus, Strg+C kopiert, Strg+V fügt ein, Strg+D dupliziert. Diese Zwischenablage gehört der Kette, nicht Windows.

Ein Pfad lässt sich nicht allein verschieben, löschen oder kopieren. Ein Abschnitt lässt sich nur auf der ersten Ebene einfügen.

### Rückgängig und wiederherstellen

Strg+Z macht rückgängig, Strg+Y stellt wieder her. Jede Änderung der Kette und jede Änderung einer Einstellung ist ein Schritt. Eine gedrückt gehaltene Taste ergibt einen einzigen Schritt. Jeder Tab hat seinen eigenen Verlauf.

## Die NAM-Modelle

Ein NAM-Modell ist eine `.nam`-Datei, die den Klang eines echten Verstärkers oder Pedals nachbildet.

### Ein Modell wählen

Strg+M öffnet auf einem NAM-Block den NAM-Modellbrowser. Er zeigt die Modelle des Ordners und seiner Unterordner. Er öffnet sich im zuletzt gelesenen Ordner, sonst im Modellordner.

Der Browser enthält der Reihe nach:

- den Ordner, den Sie eintippen und mit Eingabe bestätigen können, und die Schaltflächen „Ordner auswählen…“ und „Aktualisieren“;
- die Suche, die alle eingetippten Wörter in den Namen der Dateien und Ordner und in den Details der Modelle sucht, ohne Groß- und Kleinschreibung oder Akzente zu beachten;
- die Liste der Modelle;
- die Details des ausgewählten Modells: sein Name, sein Autor, seine Architektur, die erwartete Abtastrate, die Pegel, die es angibt. Was die Datei nicht sagt, ist „Unbekannt“;
- die zu ladende Größe, nur für ein Modell, das mehrere anbietet; die leistungsstärkste ist vorausgewählt;
- die Kontrollkästchen „Vorhören“ und „Allein abhören“;
- die Schaltflächen „Datei öffnen…“, „Laden“ und „Abbrechen“.

Strg+L geht zum Ordner, Strg+F zur Suche, Strg+R liest den Ordner neu. Nach-unten führt von der Suche zur Liste. Die Pfeiltasten bewegen sich durch die Modelle, ohne sie zu laden. Eingabe oder „Laden“ lädt das ausgewählte Modell, Esc schließt den Browser, ohne etwas zu ändern.

Strg+M auf einem Boost-Block macht daraus einen NAM-Block, der seinen Gain behält.

### Das Vorhören

„Vorhören“ ist anfangs aktiviert: Das in der Liste ausgewählte Modell spielt sofort anstelle des Modells des Blocks. „Allein abhören“ lässt den Block ohne den Rest der Kette spielen. Namplivi merkt sich beide Einstellungen. Ein Vorhören geht weder in das Rückgängigmachen noch in die gespeicherte Kette ein.

### Die Abtastrate eines Modells

Die Kette läuft mit 48 kHz. Ein Modell, das eine andere Abtastrate angibt, wird abgelehnt.

Ein Modell, das seine Abtastrate nicht angibt, fragt nach Ihrer Zustimmung, bevor es mit 48 kHz geladen wird. Namplivi merkt sich Ihre Zustimmung für diese Datei. Im Browser spielt das Vorhören es ohne Rückfrage; erst das Laden fragt.

### Roh oder Normalisiert

Die Einstellung „NAM-Ausgangsmodus“ eines NAM-Blocks hat zwei Werte. Roh spielt das Modell mit dem Pegel, mit dem es aufgenommen wurde. Normalisiert bringt seine wahrgenommene Lautheit auf einen gemeinsamen Pegel, um Modelle zu vergleichen.

Wenn Sie ein Modell laden, wechselt der Block zu Normalisiert, wenn das Modell es erlaubt, außer Sie haben auf diesem Block von Hand Roh gewählt. Normalisiert ist nicht verfügbar, wenn der Block kein Modell hat, wenn das Modell seine wahrgenommene Lautheit nicht angibt oder wenn die Korrektur 60 dB überschreiten würde.

### Ein Pedal vor dem Verstärker

Wenn Sie ein Pedalmodell vor ein Verstärkermodell setzen, stellen Sie den Block des Pedals auf Roh. In Normalisiert ändert sich sein Ausgangspegel, und der Verstärker wird nicht mehr so angesteuert wie vom echten Pedal.

## Die Impulsantworten

Eine Impulsantwort ist eine WAV-Datei, die dem Klang die Färbung einer Box oder eines Raums gibt.

Strg+R öffnet auf einem NAM-Block den Impulsantwort-Browser. Er wird wie der Modellbrowser bedient. Die gewählte Antwort spielt nach dem Modell des Blocks: Meist ist es eine Box. „Allein abhören“ lässt die Antwort hinter dem Modell des Blocks hören, ohne den Rest der Kette; es ist ausgegraut, wenn vor der Antwort kein Modell geladen ist.

Strg+R erneut auf demselben Block ersetzt seine Antwort; Strg+Z stellt die alte wieder her. Strg+Umschalt+I entfernt die Antwort aus einem NAM-Block.

Ein Block vom Typ Faltung spielt nur eine Impulsantwort, zum Beispiel einen Raum oder einen Hall. „Faltung hinzufügen…“ im Menü Kette öffnet den Browser und fügt dann den Block unter dem Namen der Datei hinzu. Strg+R ersetzt seine Antwort; er behält immer eine. Sein Mix beginnt bei 100 % für eine Box und bei 25 % für einen Raum: Namplivi erkennt eine Box daran, dass fast ihre gesamte Energie in den ersten 100 Millisekunden ankommt.

Namplivi akzeptiert WAV-Dateien in PCM mit 16, 24 oder 32 Bit oder als 32-Bit-Gleitkomma, mono oder stereo, von 8 bis 192 kHz, von höchstens 32 MiB und höchstens 20 Sekunden, sobald die Stille am Ende entfernt ist.

## Die Einstellungen der Blöcke

### Eine Einstellung ändern

Der Einstellungsbereich zeigt ein Feld für jede Zahl, ein Kontrollkästchen für jeden Schalter und eine Liste für jede Auswahl.

In einem Feld ändern Nach-oben und Nach-unten den Wert um einen kleinen Schritt, Bild-auf und Bild-ab um einen großen Schritt. Sie können auch einen Wert eintippen, die Einheit optional, dann Eingabe. Leertaste aktiviert ein Kontrollkästchen. Alt+Nach-unten öffnet eine Liste. Esc führt zum Block zurück.

Eine Einstellung, die im gewählten Modus nicht wirkt, ist ausgegraut und behält ihren Wert.

### Die kompakten Einstellungen

Die kompakten Einstellungen zeigen die Einstellungen des Blocks in einer einzigen Reihe, anstelle des Einstellungsbereichs. Strg+E oder das Kontrollkästchen „Kompakte Einstellungen“ im Menü Optionen wechselt für die ganze Anwendung zwischen beiden Ansichten.

Tab führt von der Kette zur Reihe. Nach-links und Nach-rechts wählen die Einstellung. Nach-oben und Nach-unten ändern den Wert um einen kleinen Schritt, Bild-auf und Bild-ab um einen großen Schritt, Pos1 und Ende setzen ihn auf seine Grenzen. Auf einer Zahl öffnet Eingabe ein Feld, um den Wert einzutippen. Esc führt zum Block zurück.

### Der NAM-Block

- Eingangs-Gain: wie stark das Signal das Modell ansteuert; mehr Gain ergibt mehr Sättigung.
- Ausgangslautstärke: der Pegel des Blocks nach dem Modell und seiner Impulsantwort, um ihn an die anderen Blöcke anzupassen.
- Bass, Mitten, Höhen: der Equalizer des Blocks, immer aktiv und ohne Kontrollkästchen. Bei 5 lassen sie den Klang unverändert.
- NAM-Ausgangsmodus: Roh oder Normalisiert.

### Boost

- Typ: Clean hebt nur den Pegel an; Höhen senkt die Bässe und Mitten betont die Mitten, beide mit sanfter Sättigung.
- Eingangs-Gain: wie stark der Boost den Pegel anhebt, um das Folgende anzutreiben.

### Delay

- Modus: Normal lässt den Ton, wo er ist; Ping-Pong schickt die Echos von einer Seite zur anderen; Versatz verzögert eine Seite etwas mehr als die andere.
- Zeit: die Zeit zwischen einer Note und ihrem Echo.
- Feedback: der Anteil jedes Echos, der als neues Echo zurückkommt; je größer er ist, desto länger dauern die Wiederholungen.
- Mix: das Verhältnis zwischen dem Originalklang und den Echos.
- Breite, in Ping-Pong und Versatz: die Trennung der Echos zwischen den beiden Seiten.
- Erstes Echo rechts, in Ping-Pong: Die Echos beginnen rechts.
- Abstand, in Versatz: um wie viel später das Echo der einen Seite nach dem der anderen ankommt; ein wenig verbreitert das Echo, mehr verdoppelt es.
- Rechts voraus, in Versatz: Das rechte Echo kommt zuerst an.
- Voreinstellung: setzt Modus, Zeit, Feedback und EQ auf einmal für einen bekannten Klang, etwa Slapback oder Bandecho; wird einer davon geändert, wird es wieder zu Eigene Werte.
- Mit Tempo synchronisieren: Die Zeit wird zu einem Notenwert, gewählt unter Notenwert. In einer Musiksoftware folgt das Plugin deren Tempo; sonst folgt das Delay seinem eigenen Tempo.
- Low-Cut und High-Cut der Wiederholungen: entfernen Tiefen und Höhen aus den Echos, bei jeder Wiederholung etwas mehr, wie ein Band oder ein analoges Delay.
- Bass-Kuhfilter, Mittenband und Höhen-Kuhfilter: heben oder senken Tiefen, Mitten und Höhen der Echos, jeweils mit ihrer Frequenz; das Mittenband hat auch seine Breite (Q). Bei 0 dB ist ein Band aus.
- Ein NAM-Modell auf einem Delay: Strg+M, dasselbe Tastenkürzel wie für einen NAM-Block, setzt ein Modell in die Schleife des Delays. Das erste Echo und jede Wiederholung durchlaufen es, wie eine Bandmaschine oder eine analoge Schaltung; der Originalklang nie, und ein Delay im Bypass spielt kein Modell. „Loop-Modell des Delays entfernen“ im Menü Block nimmt es weg.
- Drive und Pegel des Loop-Modells: wie stark die Echos das Modell antreiben, dann ihr Pegel danach. Das Modell gibt die Echos mit dem Pegel dessen wieder, was hineingeht, verfolgt während des Spiels: Sie sind nie lauter als Ihre Gitarre.
- Eigene Delay-Voreinstellungen: „Delay als Voreinstellung speichern…“ im Menü Block behält die Einstellungen des Delays, seine Tempo-Synchronisation und sein Loop-Modell unter einem Namen; „Delay-Voreinstellung laden…“ setzt eine auf das ausgewählte Delay, in einem Rückgängig-Schritt.

Ihre Voreinstellungen sind Dateien in Dokumente/Namplivi/Delay presets: Löschen oder teilen Sie sie dort. Das Modell einer Voreinstellung wird nur gesetzt, wenn seine Datei unverändert gefunden wird; sonst lädt das Delay ohne es und sagt es. Mit einem Loop-Modell ist die kürzeste Zeit ein Audioblock.

### Hall

- Typ: Digital, Raum, Platte oder Feder.
- Abklingzeit: die Dauer des Halls.
- Höhendämpfung: Je stärker sie ist, desto dunkler klingt der Hall.
- Mix: das Verhältnis zwischen dem Originalklang und dem Hall.
- Breite: die Ausbreitung des Halls nach links und rechts; der Originalklang bewegt sich nicht.

### Kompressor

Der Typ wählt zwischen einem Kompressor Pedal, mit wenigen einfachen Einstellungen, und einem Kompressor Studio. Jeder Typ behält seine Werte, wenn Sie zum anderen wechseln.

In Pedal:

- Sustain: wie stark der Kompressor den Pegel ausgleicht und die Noten hält.
- Attack: Schnell erfasst den Anfang jeder Note; Langsam lässt den Anschlag des Plektrums durch.
- Mix: das Verhältnis zwischen dem Originalklang und dem komprimierten Klang.
- Pegel: der Ausgangspegel, um auszugleichen, was die Kompression wegnimmt.

In Studio:

- Voreinstellung: Leicht, Sustain, Squash oder Limiter stellen auf einmal Schwelle, Ratio, Attack, Release und Ausgangs-Gain ein. Wenn Sie einen davon von Hand ändern, wechselt sie zu Eigene Werte.
- Schwelle: der Pegel, oberhalb dessen der Kompressor den Ton absenkt.
- Ratio: die Stärke der Absenkung; bei 4 kommen 4 dB über der Schwelle als 1 dB heraus.
- Attack: wie schnell der Kompressor reagiert.
- Release: wie schnell er wieder loslässt.
- Ausgangs-Gain: der Pegel nach der Kompression.
- Mix: das Verhältnis zwischen dem Originalklang und dem komprimierten Klang.

### Noise-Gate

- Schwelle: der Pegel, den das Signal erreichen muss, damit sich das Gate öffnet; darunter schließt es sich und bringt das Rauschen zum Schweigen.
- Release: wie schnell sich das Gate schließt.
- Haltezeit: wie lange das Gate offen bleibt, um das Ende der Noten nicht abzuschneiden.
- Bereich: wie stark das Gate den Ton absenkt, wenn es geschlossen ist.

### Faltung

- Pegel: der Pegel der Impulsantwort allein.
- Mix: das Verhältnis zwischen dem Originalklang und der Antwort.

## Parallel spielen

Ein paralleler Abschnitt teilt den Ton auf mehrere Pfade auf, die gleichzeitig spielen. Seine Pfade liegen auf der zweiten Ebene des Baums, und ihre Blöcke auf der dritten.

Strg+Umschalt+B öffnet das Dialogfeld „Block parallel hinzufügen“. Auf einem Block der ersten Ebene erstellt es einen Abschnitt „Parallel“ mit zwei Pfaden: den ursprünglichen Block im ersten, den neuen im zweiten. Auf einem Pfad oder einem Block in einem Pfad fügt es nach diesem einen Pfad hinzu; auf einem Abschnitt einen letzten Pfad. Ein Abschnitt hat höchstens acht Pfade, und ein Pfad enthält keinen Abschnitt.

Alt+Nach-links und Alt+Nach-rechts verschieben einen Block an das Ende des vorherigen oder nächsten Pfads. Ein geleerter Pfad verschwindet. Ein Abschnitt, der auf einen Pfad geschrumpft ist, gibt seine Blöcke an die Kette zurück, wenn weder der Abschnitt noch dieser Pfad im Bypass oder eingestellt ist. All das wird in einem Schritt rückgängig gemacht.

Die Einstellungen eines Pfads:

- Lautstärke des Pfads: sein Pegel in der Mischung des Abschnitts.
- Panorama: In der Mitte spielen beide Seiten mit voller Lautstärke; zu einer Seite hin wird die andere leiser, bis zur Stille bei 100 %. Von der Kette aus verschieben Strg+Umschalt+Nach-links und Strg+Umschalt+Nach-rechts es, Strg+Umschalt+Pos1 setzt es auf die Mitte zurück.
- Polarität umkehren: kehrt die Wellenform des Pfads um.
- Diesen Pfad stummschalten: bringt ihn zum Schweigen, ohne ihn zu entfernen.
- Diesen Pfad solo schalten: bringt die anderen Pfade des Abschnitts zum Schweigen.
- Verzögerung des Pfads: verschiebt seinen Ton zeitlich gegenüber den anderen Pfaden.

Die Einstellung des Abschnitts, „Latenzunterschiede ausgleichen“, anfangs aktiviert, verzögert die schnellsten Pfade, damit alle im Takt bleiben.

## Eine Kette speichern und öffnen

Strg+S speichert die Kette; beim ersten Mal fragt Namplivi, wohin. Strg+Umschalt+S speichert sie in einer anderen Datei. Strg+O öffnet eine gespeicherte Kette. Strg+N leert die Kette. Kettendateien haben die Endung `.namplivi` und kommen standardmäßig nach `Documents\Namplivi\Projects`.

Die Datei speichert die Kette, ihre Namen und ihre Einstellungen sowie den Speicherort der Modelle und Impulsantworten, relativ zum Ordner der Datei, wenn sie auf demselben Laufwerk liegen. Sie enthält diese Dateien nicht: Verschieben Sie die Kette und ihre Dateien zusammen, sonst findet sie sie nicht mehr. Sie speichert auch nicht die Audiokonfiguration, die zum Computer gehört. Bei jedem Speichern wird die vorherige Version zu einer `.bak`-Datei.

Eine beschädigte Datei wird abgelehnt, und die geöffnete Kette ändert sich nicht.

Vor Strg+N, Strg+O oder dem Schließen von Namplivi fragt Namplivi, ob die Änderungen gespeichert werden sollen, wenn die Kette ungespeicherte Änderungen hat. Im Tab einer Spur fragen Strg+N und Strg+O nichts: Strg+Z macht rückgängig. Während eines Updates fragt Namplivi nichts: Es legt die Änderungen beiseite und gibt sie beim nächsten Start zurück.

## TONE3000

TONE3000 ist eine kostenlose Website mit Modellen und Impulsantworten. Sie verlangt ein Konto, ebenfalls kostenlos. Strg+T öffnet das TONE3000-Fenster von Namplivi.

### Anmelden

„Bei TONE3000 anmelden“ öffnet Ihren Browser; sobald Sie angemeldet sind, schickt er Sie zu Namplivi zurück. Wenn das nicht funktioniert, zeigt „Mit einem Code anmelden“ einen Code, den Sie auf der Anmeldeseite von TONE3000 eintippen: „Code kopieren“ kopiert ihn, „Anmeldeseite öffnen“ kopiert ihn und öffnet die Seite. Namplivi bewahrt die Anmeldung in der Windows-Anmeldeinformationsverwaltung auf. TONE3000, Von TONE3000 abmelden vergisst sie.

### Suchen

- Liste: Suche, Favoriten, Im Trend, Neu oder Meine Downloads bei TONE3000.
- Typ: NAM-Modelle, Impulsantworten oder Alle.
- Gerät: Kontrollkästchen für Verstärker und Box, Verstärkertopteil, Box, Pedal, Studiogerät, Akustischer Raum, Experimentell. Leertaste aktiviert, Eingabe lädt die Liste neu. Ist kein Kästchen aktiviert, gilt das wie alle.
- Architektur: A2, A1 oder Eigene.
- Filtern, in Suche, Favoriten und Meine Downloads: einige Wörter, dann Eingabe.
- Sortieren nach, nur in Suche: Relevanz, Im Trend, Neueste oder Am häufigsten heruntergeladen.

Die Liste „Sounds“ zeigt die Ergebnisse, und „Sound-Details“ die Details des ausgewählten Sounds: Ersteller, Lizenz, Anzahl der Modelle, Beschreibung. Strg+D fügt den Sound Ihren Favoriten hinzu oder entfernt ihn daraus.

### Herunterladen

Eingabe öffnet einen Sound. Aktivieren Sie mit Leertaste die Modelle, die Sie möchten, und wählen Sie dann die Download-Schaltfläche, die sagt, was sie holen wird. Ein bereits heruntergeladenes Modell trägt den Vermerk „bereits heruntergeladen“. Esc bricht einen laufenden Download ab, geht dann zurück und schließt dann das Fenster.

Die Modelle kommen in Ihren Modellordner, die Impulsantworten in Ihren Impulsantwortordner, jeder Sound in einen eigenen Ordner mit dem Namen „Ersteller - Titel“.

## Das Plugin in einer Musiksoftware

Das Installationsprogramm legt das VST3-Plugin in den VST3-Ordner von Windows. Fügen Sie den Effekt Namplivi auf einer Spur Ihrer Musiksoftware ein.

Das Fenster des Plugins hat eine Schaltfläche „In Namplivi bearbeiten“. Sie startet die Anwendung, wenn sie nicht geöffnet ist, und öffnet darin einen Tab für diese Spur. Der Tab trägt den Namen der Spur, gefolgt vom Namen der Musiksoftware, wenn sie ihn angibt; benennt die Software die Spur nicht, heißt er „Instanz 1“, „Instanz 2“. In diesem Tab bauen Sie die Kette wie im lokalen Tab auf.

Strg+Tab und Strg+Umschalt+Tab wechseln von einem Tab zum anderen, Strg+1 bis Strg+9 gehen zu einem Tab nach seiner Position. Strg+F4 schließt den Tab einer Spur; der lokale Tab wird nicht geschlossen.

Der Tab einer Spur hat eine Einstellung „Eingangsmodus“: Mittelwert beider Kanäle, Nur links, Nur rechts oder Dual-Mono.

Die Musiksoftware startet das Audio und verwaltet die Geräte: F4 und F5 haben in diesem Tab keine Funktion. Sie kann zwei Einstellungen des Plugins automatisieren, Eingangs-Gain und Ausgangslautstärke. Die Kette wird mit dem Projekt der Musiksoftware gespeichert; in diesem Tab speichert Strg+S eine Kopie davon in einer Datei.

Eine Instanz, die mit keiner Anwendung verbunden ist, hat keine Not-Stummschaltung: Verwenden Sie dann die Befehle Ihrer Musiksoftware.

Die Anwendung und das Plugin müssen dieselbe Version haben. Das Installationsprogramm richtet beide zusammen ein.

## Die Einstellungen der Anwendung

### Audio

F4 öffnet die Audiokonfiguration:

- ASIO-Treiber, und die Schaltfläche „Treiber-Bedienfeld…“, die die Einstellungen des Treibers öffnet;
- Abtastrate in Hertz; die Kette läuft immer mit 48 kHz, und Namplivi wandelt die anderen Abtastraten um;
- Angeforderte Periode in Samples;
- Eingangskanal;
- Ausgangsgerät: die Ausgänge des ASIO-Treibers oder ein Windows-Gerät, das Latenz hinzufügt;
- Linker Ausgangskanal und Rechter Ausgangskanal;
- die Schaltflächen „Geräte aktualisieren“, „Übernehmen“ und „Abbrechen“.

Namplivi behält diese Konfiguration für die nächsten Starts. Verschwindet der Treiber, zum Beispiel wenn das Interface ausgesteckt wird, öffnet Namplivi ihn von selbst wieder, sobald er zurückkommt.

Strg+I öffnet das Fenster „Audio- und Modellstatus“: den tatsächlichen Treiber, die tatsächliche Abtastrate und Periode, die Gesamtlatenz, die Spitzenpegel, die Last, die Fehler und das Modell des ausgewählten Blocks. Esc schließt es.

Strg+L öffnet die numerische Messanzeige des ausgewählten NAM-Blocks. „Zwei Sekunden messen“ misst die Pegel am Eingang von Namplivi, am Eingang des Modells und am Ausgang des Blocks. Das Audio muss gestartet sein.

### Sprache

Namplivi spricht Deutsch, Englisch, Spanisch, Französisch, Italienisch, Japanisch und brasilianisches Portugiesisch. Es übernimmt die Sprache von Windows, oder Englisch, wenn Windows eine andere spricht. Das Untermenü Optionen, Sprache wechselt sie sofort, und Namplivi merkt sich Ihre Wahl.

### Ordner

Optionen, Ordner… wählt den Modellordner und den Impulsantwortordner. Standardmäßig sind das `Documents\Namplivi\Models` und `Documents\Namplivi\Impulse responses`. Ein Wechsel des Ordners verschiebt keine Datei.

### Updates

Beim Start sucht Namplivi nach einer neueren Version und bietet sie Ihnen an, wenn es eine findet. Hilfe, Nach Updates suchen… führt dieselbe Suche jederzeit aus. Wenn Sie zustimmen, lädt Namplivi die Version herunter, prüft ihre Signatur, schließt sich, installiert sie und startet neu.

### Ein Problem melden

Melden Sie ein Problem in den [Issues](https://github.com/thyhellcat/namplivi/issues) von Namplivi. Hängen Sie die Datei `namplivi.log` an: Hilfe, Protokollordner öffnen öffnet ihren Ordner, mit der Datei ausgewählt. Bevor Sie das Problem nachstellen, aktivieren Sie Hilfe, Detailliertes Protokoll: Die Datei sagt dann mehr.

## Namplivi auf dem Mac

Namplivi läuft auch unter macOS 11 oder neuer, auf einem Mac mit Apple-Silicon-Prozessor. Macs mit Intel-Prozessor werden nicht unterstützt. Der Ton läuft über Core Audio, die Sprache über VoiceOver.

An anderen Stellen dieses Handbuchs sind die Tasten die von Windows. Auf dem Mac ersetzt Befehl die Strg-Taste und Wahl die Alt-Taste; wo Befehl eine Tastenkombination von macOS belegen würde, nimmt Namplivi die Taste Control. Das nächste Kapitel nennt die Tasten des Mac.

### Die Audiokonfiguration auf dem Mac

„Einstellungen…“ im Menü Namplivi öffnet die Audiokonfiguration, ebenso <!-- settings-chord-mac --> und F4:

- Eingangsgerät: das Gerät, über das die Gitarre hereinkommt, zum Beispiel Ihr Audio-Interface. Die Liste zeigt nur die Geräte, die aufnehmen;
- Ausgangsgerät: das Gerät, zu dem der Ton geht. Die Wahl des Eingangs stellt hier dasselbe Gerät ein, wenn es wiedergibt; Sie können danach ein anderes wählen;
- Abtastrate in Hertz und Angeforderte Periode in Samples, wie unter Windows;
- Eingangskanal, unter den Kanälen des Eingangsgeräts;
- Linker Ausgangskanal und Rechter Ausgangskanal, unter den Kanälen des Ausgangsgeräts;
- die Schaltflächen „Geräte aktualisieren“, „Übernehmen“ und „Abbrechen“.

Ein anderes Ausgangsgerät als das Eingangsgerät fügt Latenz hinzu; Namplivi hält beide im Gleichschritt. Ein einziges Interface für Eingang und Ausgang gibt die kürzeste Latenz.

Wenn Namplivi zum ersten Mal ein Eingangsgerät öffnet, fragt macOS nach dem Zugriff auf das Mikrofon. Erlauben Sie ihn: ohne diesen Zugriff kommt der Ton der Gitarre nicht an.

### Die Funktionstasten

Namplivi verwendet die Funktionstasten: F1 für die Hilfe, F2 zum Umbenennen, F4 für die Audiokonfiguration, F5 zum Starten des Tons. Auf den meisten Mac-Tastaturen stellen diese Tasten zuerst die Helligkeit, die Lautstärke oder die Wiedergabe ein. Halten Sie die Taste Fn, oder Globus, und drücken Sie F1, um F1 zu erhalten.

Um Fn nicht mehr zu halten, öffnen Sie Systemeinstellungen, Tastatur, Tastaturkurzbefehle …, Funktionstasten, und schalten Sie „Die Tasten F1, F2 usw. als Standard-Funktionstasten verwenden“ ein. Fn gibt dann die Helligkeit und die Lautstärke.

## Die Tastenkombinationen auf dem Mac

Die Tasten des Mac, Menü für Menü:

<!-- shortcuts-mac -->

## Die Tastenkombinationen

<!-- shortcuts -->
