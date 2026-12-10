# Manuale di Namplivi

Namplivi è una pedaliera per chitarra basata su Neural Amp Modeler. Si comanda interamente dalla tastiera, con uno screen reader. L'ultimo capitolo riporta tutte le scorciatoie.

## Prima di iniziare

Namplivi richiede Windows 11 a 64 bit, su un processore che supporta le istruzioni AVX2, un driver ASIO e uno screen reader. Windows 10 dovrebbe funzionare, ma non è stato provato. Il programma di installazione si scarica dalla [pagina delle versioni](https://github.com/thyhellcat/namplivi/releases/latest).

## Il silenziamento di emergenza

Un innesco, o un modello molto più forte del precedente, può uscire molto forte in una cuffia o negli altoparlanti.

Ctrl+Maiusc+Spazio silenzia subito l'audio, senza dissolvenza, anche quando Namplivi non ha il focus. Il silenziamento vale per la scheda locale e per ogni istanza del plugin collegata all'applicazione.

Una nuova pressione riporta l'audio. Per 1,5 secondi dopo l'ultima pressione, una pressione silenzia soltanto: la ripetizione del tasto non riporta l'audio per errore. Anche F5 riporta l'audio.

## Primo suono

1. Avvia Namplivi.
2. F4 apre la configurazione audio. Scegli il driver ASIO, il canale di ingresso della tua chitarra e il dispositivo di uscita, poi «Applica».
3. Ctrl+B apre la finestra di dialogo «Aggiungi un blocco». Il tipo NAM è già scelto. Scegli «OK».
4. Ctrl+M apre la finestra Esplora modelli NAM. Scegli un modello, poi «Carica».
5. F5 avvia l'audio. Una nuova pressione di F5 lo arresta.

Se non esce nulla, Ctrl+I mostra lo stato dell'audio.

## Orientarsi

### La finestra

La finestra principale contiene l'albero della catena, il riquadro delle impostazioni dell'elemento selezionato, il pulsante «Guida alla tastiera» e le schede. Tab e Maiusc+Tab passano dall'uno all'altro. Invio su un blocco porta alle sue impostazioni, Esc riporta al blocco.

Alt apre la barra dei menu. Il tasto Applicazioni o Maiusc+F10 apre il menu contestuale dell'elemento selezionato, con tre sottomenu: Blocco, Modifica e Catena.

Un comando che non può agire dove ti trovi è disattivato nei menu. La sua scorciatoia dice perché si rifiuta.

### L'albero della catena

La catena è un albero. I blocchi sono al primo livello, e il suono li attraversa dall'alto in basso. Le frecce percorrono la catena; Freccia destra e Freccia sinistra aprono e chiudono una sezione parallela.

Ogni blocco ha una casella di controllo: selezionata, il blocco suona; deselezionata, lascia passare il suono senza cambiarlo. Spazio seleziona o deseleziona. Anche le sezioni e i percorsi hanno la loro casella.

### F1

F1 funziona ovunque: nella finestra principale e in ogni finestra di dialogo.

Una pressione legge la guida dell'elemento che ha il focus: per un blocco, il suo tipo e le sue scorciatoie; per un'impostazione, i suoi limiti, la sua unità e i tasti che la cambiano; per un pulsante, ciò che fa.

Due pressioni rapide aprono questa guida in una finestra, seguita dall'elenco di tutti i comandi, con le loro scorciatoie e se sono disponibili dove ti trovi. Esc chiude la finestra.

### La palette di ricerca

Ctrl+Maiusc+P apre la palette di ricerca. Digita qualche parola: trova i comandi il cui nome o la cui guida la contiene. Tutte le parole devono essere trovate; maiuscole e accenti non contano. Freccia giù o Tab porta ai risultati, Invio esegue il comando scelto, F1 legge la sua guida, Esc chiude la palette.

Un primo carattere cambia ciò che cerca:

- `@`: un blocco della catena, che la palette seleziona;
- `#`: un'impostazione del blocco selezionato, su cui la palette mette il focus;
- `?`: la guida di un comando, senza eseguirlo;
- `>`, o niente: i comandi.

### Gli annunci e il Registro

Al livello Minimo, quello iniziale, Namplivi annuncia gli errori, gli incidenti audio e il silenziamento di emergenza. Il livello Normale annuncia anche il modello o la risposta all'impulso scelti, l'apertura e il salvataggio di una catena, l'annullamento e il ripristino, l'avvio e l'arresto dell'audio. Il sottomenu Opzioni, Livello degli annunci sceglie il livello.

Ctrl+J apre il Registro: l'elenco degli ultimi 500 eventi dall'avvio di Namplivi. Invio apre il testo di un evento. Esc riporta dove eri.

## Costruire una catena

### Aggiungere un blocco

Ctrl+B apre la finestra di dialogo «Aggiungi un blocco». Scegli il tipo, poi il nome, che segue il tipo finché non lo cambi. Il blocco arriva dopo l'elemento selezionato, alla fine del percorso selezionato, o alla fine della catena se non è selezionato nulla.

Ogni effetto ha anche la sua scorciatoia diretta, che apre la stessa finestra di dialogo con il tipo già scelto: Ctrl+Maiusc+O per un boost, Ctrl+Maiusc+D per un delay, Ctrl+Maiusc+R per un riverbero, Ctrl+Maiusc+C per un compressore, Ctrl+Maiusc+G per un noise gate. «Aggiungi una convoluzione…», nel menu Catena, apre direttamente la finestra Esplora risposte all'impulso.

### Rinominare e spostare

F2 rinomina l'elemento selezionato. Due elementi vicini non possono avere lo stesso nome. Quando un nome è già in uso, l'aggiunta, l'incolla e la duplicazione aggiungono «(2)», «(3)».

Alt+Freccia su e Alt+Freccia giù spostano l'elemento prima o dopo il suo vicino.

### Eliminare, copiare, incollare

Canc elimina l'elemento selezionato, senza chiedere: Ctrl+Z lo ripristina. Il focus va all'elemento successivo, altrimenti al precedente, altrimenti al genitore.

Ctrl+X taglia, Ctrl+C copia, Ctrl+V incolla, Ctrl+D duplica. Questi appunti sono quelli della catena, non quelli di Windows.

Un percorso non si sposta, non si elimina e non si copia da solo. Una sezione si incolla solo al primo livello.

### Annullare e rifare

Ctrl+Z annulla, Ctrl+Y rifà. Ogni modifica della catena e ogni cambio di impostazione è un passo. Un tasto tenuto premuto fa un solo passo. Ogni scheda ha la sua cronologia.

## I modelli NAM

Un modello NAM è un file `.nam` che riproduce il suono di un amplificatore o di un pedale reali.

### Scegliere un modello

Ctrl+M, su un blocco NAM, apre la finestra Esplora modelli NAM. Mostra i modelli della cartella e delle sue sottocartelle. Si apre nell'ultima cartella letta, altrimenti nella cartella dei modelli.

La finestra contiene, in ordine:

- la cartella, che puoi digitare e confermare con Invio, e i pulsanti «Scegli una cartella…» e «Aggiorna»;
- la ricerca, che cerca tutte le parole digitate nei nomi dei file e delle cartelle e nei dettagli dei modelli, senza tenere conto di maiuscole né accenti;
- l'elenco dei modelli;
- i dettagli del modello selezionato: il suo nome, il suo autore, la sua architettura, la frequenza attesa, i livelli che dichiara. Ciò che il file non dice è «Sconosciuto»;
- la dimensione da caricare, solo per un modello che ne propone diverse; la più potente è scelta in anticipo;
- le caselle «Preascolto» e «Ascolta da solo»;
- i pulsanti «Apri un file…», «Carica» e «Annulla».

Ctrl+L va alla cartella, Ctrl+F alla ricerca, Ctrl+R rilegge la cartella. Freccia giù, dalla ricerca, porta all'elenco. Le frecce percorrono i modelli senza caricarli. Invio o «Carica» carica il modello selezionato, Esc chiude la finestra senza cambiare nulla.

Ctrl+M su un blocco Boost lo trasforma in un blocco NAM, che mantiene il suo guadagno.

### Il preascolto

«Preascolto» è selezionata all'inizio: il modello selezionato nell'elenco suona subito al posto di quello del blocco. «Ascolta da solo» fa suonare il blocco senza il resto della catena. Namplivi ricorda queste due scelte. Un preascolto non entra né nell'annullamento né nella catena salvata.

### La frequenza di un modello

La catena funziona a 48 kHz. Un modello che dichiara un'altra frequenza viene rifiutato.

Un modello che non dichiara la sua frequenza chiede il tuo consenso prima di essere caricato a 48 kHz. Namplivi ricorda il tuo consenso per quel file. Nella finestra Esplora, il preascolto lo riproduce senza chiedere; è il caricamento che chiede.

### Grezzo o Normalizzato

L'impostazione «Modalità di uscita NAM» di un blocco NAM ha due valori. Grezzo riproduce il modello al livello a cui è stato registrato. Normalizzato porta il suo volume percepito a un livello comune, per confrontare i modelli.

Quando carichi un modello, il blocco passa a Normalizzato se il modello lo consente, salvo se hai scelto Grezzo a mano su quel blocco. Normalizzato non è disponibile quando il blocco non ha un modello, quando il modello non dichiara il suo volume percepito, o quando la correzione supererebbe 60 dB.

### Un pedale prima dell'amplificatore

Se metti un modello di pedale prima di un modello di amplificatore, passa il blocco del pedale a Grezzo. In Normalizzato, il suo livello di uscita cambia, e l'amplificatore non viene più pilotato come dal pedale vero.

## Le risposte all'impulso

Una risposta all'impulso è un file WAV che dà al suono il colore di una cassa o di una stanza.

Ctrl+R, su un blocco NAM, apre la finestra Esplora risposte all'impulso. Si percorre come quella dei modelli. La risposta scelta suona dopo il modello del blocco: di solito è una cassa. «Ascolta da solo» fa sentire la risposta dietro il modello del blocco, senza il resto della catena; è disattivata quando nessun modello è caricato prima della risposta.

Ctrl+R di nuovo sullo stesso blocco sostituisce la sua risposta; Ctrl+Z rimette la precedente. Ctrl+Maiusc+I toglie la risposta da un blocco NAM.

Un blocco Convoluzione riproduce solo una risposta all'impulso, per esempio una stanza o un riverbero. «Aggiungi una convoluzione…», nel menu Catena, apre la finestra Esplora, poi aggiunge il blocco con il nome del file. Ctrl+R sostituisce la sua risposta; ne mantiene sempre una. Il suo Mix parte dal 100% per una cassa e dal 25% per una stanza: Namplivi riconosce una cassa dal fatto che quasi tutta la sua energia arriva nei primi 100 millisecondi.

Namplivi accetta file WAV PCM a 16, 24 o 32 bit o in virgola mobile a 32 bit, mono o stereo, da 8 a 192 kHz, di 32 MiB al massimo e di 20 secondi al massimo una volta tolto il silenzio finale.

## Le impostazioni dei blocchi

### Cambiare un'impostazione

Il riquadro delle impostazioni mostra un campo per ogni numero, una casella per ogni interruttore e un elenco per ogni scelta.

In un campo, Freccia su e Freccia giù cambiano il valore di un passo piccolo, PagSu e PagGiù di un passo grande. Puoi anche digitare un valore, con l'unità facoltativa, poi Invio. Spazio seleziona una casella. Alt+Freccia giù apre un elenco. Esc riporta al blocco.

Un'impostazione che non agisce nella modalità scelta è disattivata e mantiene il suo valore.

### Le impostazioni compatte

Le impostazioni compatte mostrano le impostazioni del blocco su una sola riga, al posto del riquadro. Ctrl+E, o la casella «Impostazioni compatte» del menu Opzioni, passa da una vista all'altra per tutta l'applicazione.

Tab, dalla catena, porta alla riga. Freccia sinistra e Freccia destra scelgono l'impostazione. Freccia su e Freccia giù cambiano il valore di un passo piccolo, PagSu e PagGiù di un passo grande, Home e Fine lo portano ai suoi limiti. Su un numero, Invio apre un campo per digitare il valore. Esc riporta al blocco.

### Il blocco NAM

- Guadagno di ingresso: la forza con cui il segnale pilota il modello; più guadagno dà più saturazione.
- Volume di uscita: il livello del blocco dopo il modello e la sua risposta all'impulso, per accordarlo agli altri blocchi.
- Bassi, Medi, Alti: l'equalizzatore del blocco, sempre attivo e senza casella. A 5, lasciano il suono così com'è.
- Modalità di uscita NAM: Grezzo o Normalizzato.

### Boost

- Tipo: Pulito alza solo il livello; Alti taglia i bassi e Medi accentua i medi, entrambi saturando dolcemente.
- Guadagno di ingresso: di quanto il boost alza il livello, per spingere ciò che lo segue.

### Delay

- Modalità: Normale lascia il suono dov'è; Ping-pong manda gli echi da un lato all'altro; Sfasamento ritarda un lato un po' più dell'altro.
- Tempo: il tempo tra una nota e la sua eco.
- Feedback: la parte di ogni eco che ritorna come nuova eco; più è grande, più le ripetizioni durano.
- Mix: l'equilibrio tra il suono originale e gli echi.
- Larghezza, in Ping-pong e in Sfasamento: la separazione degli echi tra i due lati.
- Primo eco a destra, in Ping-pong: gli echi partono da destra.
- Scarto, in Sfasamento: di quanto l'eco di un lato arriva dopo quella dell'altro; poco allarga l'eco, di più la sdoppia.
- Destra in anticipo, in Sfasamento: l'eco di destra arriva per prima.
- Preset: imposta in una volta modalità, tempo, feedback ed equalizzatore per un suono noto, come Slapback o Eco a nastro; cambiarne uno lo riporta a Personalizzato.
- Sincronizza all'andamento: il tempo diventa un valore di nota, scelto in Valore di nota. In un software musicale il plugin segue il suo andamento; altrove il delay segue il proprio Andamento.
- Taglio basso e taglio alto delle ripetizioni: tolgono bassi e alti dagli echi, un po' di più a ogni ripetizione, come un nastro o un delay analogico.
- Shelf basso, banda media e shelf alto: alzano o abbassano bassi, medi e alti degli echi, ciascuno con la sua frequenza; la banda media ha anche la sua larghezza (Q). A 0 dB una banda è spenta.
- Un modello NAM su un delay: Ctrl+M, la stessa scorciatoia di un blocco NAM, mette un modello nel loop del delay. Il primo eco e ogni ripetizione lo attraversano, come una macchina a nastro o un circuito analogico; il suono originale mai, e un delay in bypass non suona alcun modello. «Rimuovi il modello di loop del delay», nel menu Blocco, lo toglie.
- Spinta e livello del modello di loop: quanto gli echi spingono il modello, poi il loro livello dopo di esso. Il modello restituisce gli echi al livello di ciò che vi entra, misurato al caricamento: non sono mai più forti della tua chitarra.
- I tuoi preset di delay: «Salva il delay come preset…», nel menu Blocco, conserva le impostazioni del delay, la sincronizzazione all'andamento e il modello di loop con un nome; «Carica un preset di delay…» ne applica uno al delay selezionato, in un solo passo di annullamento.

I tuoi preset sono file in Documenti/Namplivi/Delay presets: eliminali o condividili da lì. Il modello di un preset viene rimesso solo se il suo file è ritrovato invariato; altrimenti il delay si carica senza e lo dice. Con un modello di loop, il tempo più breve è un blocco audio.

### Riverbero

- Tipo: Digitale, Stanza, Piastra o Molla.
- Decadimento: la durata del riverbero.
- Smorzamento delle alte frequenze: più è forte, più il riverbero suona scuro.
- Mix: l'equilibrio tra il suono originale e il riverbero.
- Larghezza: l'estensione del riverbero a sinistra e a destra; il suono originale non si sposta.

### Compressore

Il Tipo sceglie tra un compressore Pedale, con pochi controlli semplici, e un compressore Studio. Ogni tipo mantiene i suoi valori quando passi all'altro.

In Pedale:

- Sustain: quanto il compressore uniforma il livello e sostiene le note.
- Attacco: Veloce afferra l'inizio di ogni nota; Lento lascia passare l'attacco del plettro.
- Mix: l'equilibrio tra il suono originale e il suono compresso.
- Livello: il livello di uscita, per compensare ciò che la compressione toglie.

In Studio:

- Preset: Leggero, Sustain, Squash o Limiter regolano in un colpo la soglia, il rapporto, l'attacco, il rilascio e il guadagno di uscita. Cambiarne uno a mano passa a Personalizzato.
- Soglia: il livello sopra il quale il compressore abbassa il suono.
- Rapporto: la forza della riduzione; a 4, 4 dB sopra la soglia escono come 1 dB.
- Attacco: la velocità con cui il compressore reagisce.
- Rilascio: la velocità con cui rilascia.
- Guadagno di uscita: il livello dopo la compressione.
- Mix: l'equilibrio tra il suono originale e il suono compresso.

### Noise gate

- Soglia: il livello che il segnale deve raggiungere perché il gate si apra; al di sotto, si chiude e fa tacere il rumore.
- Rilascio: la velocità con cui il gate si chiude.
- Mantenimento: quanto tempo il gate resta aperto, per non tagliare la fine delle note.
- Escursione: di quanto il gate abbassa il suono quando è chiuso.

### Convoluzione

- Livello: il livello della sola risposta all'impulso.
- Mix: l'equilibrio tra il suono originale e la risposta.

## Suonare in parallelo

Una sezione parallela divide il suono tra più percorsi, che suonano contemporaneamente. I suoi percorsi sono al secondo livello dell'albero, e i loro blocchi al terzo.

Ctrl+Maiusc+B apre la finestra di dialogo «Aggiungi un blocco in parallelo». Su un blocco del primo livello, crea una sezione «Parallelo» a due percorsi: il blocco originale nel primo, il nuovo nel secondo. Su un percorso o un blocco di un percorso, aggiunge un percorso dopo quello; su una sezione, un ultimo percorso. Una sezione ha al massimo otto percorsi, e un percorso non contiene sezioni.

Alt+Freccia sinistra e Alt+Freccia destra spostano un blocco alla fine del percorso precedente o successivo. Un percorso svuotato scompare. Una sezione ridotta a un percorso restituisce i suoi blocchi alla catena, se né la sezione né quel percorso sono in bypass o regolati. Tutto questo si annulla in un passo.

Le impostazioni di un percorso:

- Volume del percorso: il suo livello nel mix della sezione.
- Panorama: al centro, i due lati suonano a pieno volume; verso un lato, l'altro si abbassa, fino al silenzio al 100%. Dalla catena, Ctrl+Maiusc+Freccia sinistra e Ctrl+Maiusc+Freccia destra lo spostano, Ctrl+Maiusc+Home lo riporta al centro.
- Inverti polarità: capovolge la forma d'onda del percorso.
- Silenzia questo percorso: lo fa tacere senza toglierlo.
- Metti in solo questo percorso: fa tacere gli altri percorsi della sezione.
- Ritardo del percorso: sposta il suo suono rispetto agli altri percorsi.

L'impostazione della sezione, «Compensa le differenze di latenza», selezionata all'inizio, ritarda i percorsi più veloci perché tutti restino a tempo.

## Salvare e aprire una catena

Ctrl+S salva la catena; la prima volta, Namplivi chiede dove. Ctrl+Maiusc+S la salva in un altro file. Ctrl+O apre una catena salvata. Ctrl+N svuota la catena. I file di catena hanno l'estensione `.namplivi` e vanno per impostazione predefinita in `Documents\Namplivi\Projects`.

Il file conserva la catena, i suoi nomi e le sue impostazioni, e la posizione dei modelli e delle risposte all'impulso, relativa alla cartella del file quando sono sullo stesso disco. Non contiene quei file: sposta la catena e i suoi file insieme, altrimenti non li trova più. Non conserva nemmeno la configurazione audio, che appartiene al computer. A ogni salvataggio, la versione precedente diventa un file `.bak`.

Un file danneggiato viene rifiutato, e la catena aperta non cambia.

Prima di Ctrl+N, Ctrl+O o della chiusura di Namplivi, se la catena ha modifiche non salvate, Namplivi chiede se salvarle. Nella scheda di una traccia, Ctrl+N e Ctrl+O non chiedono nulla: Ctrl+Z annulla. Durante un aggiornamento, Namplivi non chiede nulla: mette da parte le modifiche e le restituisce all'avvio successivo.

## TONE3000

TONE3000 è un sito gratuito di modelli e di risposte all'impulso. Richiede un account, anch'esso gratuito. Ctrl+T apre la finestra TONE3000 di Namplivi.

### Accedere

«Accedi a TONE3000» apre il tuo browser; una volta effettuato l'accesso, ti riporta a Namplivi. Se non funziona, «Accedi con un codice» mostra un codice da digitare nella pagina di accesso di TONE3000: «Copia il codice» lo copia, «Apri la pagina di accesso» lo copia e apre la pagina. Namplivi conserva l'accesso in Gestione credenziali di Windows. TONE3000, Disconnetti da TONE3000 lo dimentica.

### Cercare

- Elenco: Ricerca, Preferiti, Di tendenza, Novità o I miei download su TONE3000.
- Tipo: Modelli NAM, Risposte all'impulso o Tutto.
- Attrezzatura: caselle per Amplificatore e cassa, Testata, Cassa, Pedale, Outboard da studio, Spazio acustico, Sperimentale. Spazio seleziona, Invio ricarica l'elenco. Nessuna casella selezionata vale tutte.
- Architettura: A2, A1 o Personalizzata.
- Filtra, in Ricerca, Preferiti e I miei download su TONE3000: qualche parola, poi Invio.
- Ordina per, solo in Ricerca: Pertinenza, Di tendenza, Più recenti o Più scaricati.

L'elenco «Suoni» dà i risultati, e la «Scheda del suono» i dettagli del suono selezionato: autore, licenza, numero di modelli, descrizione. Ctrl+D aggiunge il suono ai tuoi preferiti o lo toglie.

### Scaricare

Invio apre un suono. Seleziona con Spazio i modelli che vuoi, poi scegli il pulsante di download, che dice cosa prenderà. Un modello già scaricato porta la dicitura «già scaricato». Esc annulla un download in corso, poi torna indietro, poi chiude la finestra.

I modelli vanno nella tua cartella dei modelli, le risposte all'impulso nella tua cartella delle risposte all'impulso, ogni suono nella sua cartella chiamata «Autore - Titolo».

## Il plugin in un software musicale

Il programma di installazione mette il plugin VST3 nella cartella VST3 di Windows. Aggiungi l'effetto Namplivi su una traccia del tuo software musicale.

La finestra del plugin ha un pulsante «Modifica in Namplivi». Avvia l'applicazione se non è aperta, e le apre una scheda per quella traccia. La scheda porta il nome della traccia, seguito dal nome del software musicale se lo fornisce; se il software non dà un nome alla traccia, si chiama «Istanza 1», «Istanza 2». In questa scheda, costruisci la catena come nella scheda locale.

Ctrl+Tab e Ctrl+Maiusc+Tab passano da una scheda all'altra, da Ctrl+1 a Ctrl+9 vanno a una scheda in base alla sua posizione. Ctrl+F4 chiude la scheda di una traccia; la scheda locale non si chiude.

La scheda di una traccia ha un'impostazione «Modalità di ingresso»: Media dei due canali, Solo sinistro, Solo destro o Doppio mono.

Il software musicale avvia l'audio e gestisce i dispositivi: F4 e F5 non servono in questa scheda. Può automatizzare due impostazioni del plugin, Guadagno di ingresso e Volume di uscita. La catena si salva con il progetto del software musicale; in questa scheda, Ctrl+S ne salva una copia in un file.

Un'istanza che non è collegata a nessuna applicazione non ha silenziamento di emergenza: usa allora i comandi del tuo software musicale.

L'applicazione e il plugin devono essere della stessa versione. Il programma di installazione li installa insieme.

## Le impostazioni dell'applicazione

### Audio

F4 apre la configurazione audio:

- Driver ASIO, e il pulsante «Pannello del driver…» che apre le impostazioni del driver;
- Frequenza di campionamento in hertz; la catena funziona sempre a 48 kHz e Namplivi converte le altre frequenze;
- Periodo richiesto in campioni;
- Canale di ingresso;
- Dispositivo di uscita: le uscite del driver ASIO, o un dispositivo di Windows, che aggiunge latenza;
- Canale di uscita sinistro e Canale di uscita destro;
- i pulsanti «Aggiorna dispositivi», «Applica» e «Annulla».

Namplivi conserva questa configurazione per i prossimi avvii. Se il driver scompare, per esempio quando l'interfaccia viene scollegata, Namplivi lo riapre da solo quando ritorna.

Ctrl+I apre la finestra «Stato dell'audio e del modello»: il driver, la frequenza e il periodo effettivi, la latenza totale, i livelli di picco, il carico, gli errori e il modello del blocco selezionato. Esc la chiude.

Ctrl+L apre il Misuratore numerico NAM del blocco NAM selezionato. «Misura due secondi» misura i livelli all'ingresso di Namplivi, all'ingresso del modello e all'uscita del blocco. L'audio deve essere avviato.

### Lingua

Namplivi parla francese, giapponese, inglese, italiano, portoghese del Brasile, spagnolo e tedesco. Prende la lingua di Windows, o l'inglese se Windows ne parla un'altra. Il sottomenu Opzioni, Lingua la cambia subito, e Namplivi ricorda la tua scelta.

### Cartelle

Opzioni, Cartelle… sceglie la cartella dei modelli e la cartella delle risposte all'impulso. Per impostazione predefinita, sono `Documents\Namplivi\Models` e `Documents\Namplivi\Impulse responses`. Cambiare cartella non sposta alcun file.

### Aggiornamenti

All'avvio, Namplivi cerca una versione più recente e te la propone se ne trova una. Guida, Cerca aggiornamenti… fa la stessa ricerca in qualsiasi momento. Se accetti, Namplivi scarica la versione, verifica la sua firma, si chiude, la installa e si riavvia.

### Segnalare un problema

Segnala un problema nelle [Issues](https://github.com/thyhellcat/namplivi/issues) di Namplivi. Allega il file `namplivi.log`: Guida, Apri la cartella del registro apre la sua cartella, con il file selezionato. Prima di riprodurre il problema, seleziona Guida, Registro dettagliato: il file dirà di più.

## Namplivi su Mac

Namplivi funziona anche su macOS 11 o successivo, su un Mac con processore Apple Silicon. I Mac con processore Intel non sono supportati. Il suono passa per Core Audio, la voce per VoiceOver.

Nel resto di questo manuale, i tasti sono quelli di Windows. Su Mac, Comando sostituisce Ctrl e Opzione sostituisce Alt; quando Comando prenderebbe una scorciatoia di macOS, Namplivi usa il tasto Control. Il capitolo seguente riporta i tasti del Mac.

### La configurazione audio su Mac

«Impostazioni…», nel menu Namplivi, apre la configurazione audio, come <!-- settings-chord-mac --> e F4:

- Dispositivo di ingresso: quello da cui entra la chitarra, per esempio la tua interfaccia audio. L'elenco mostra solo i dispositivi che registrano;
- Dispositivo di uscita: quello a cui va il suono. Scegliere l'ingresso vi imposta lo stesso dispositivo quando riproduce; puoi sceglierne un altro in seguito;
- Frequenza di campionamento in hertz e Periodo richiesto in campioni, come su Windows;
- Canale di ingresso, tra i canali del dispositivo di ingresso;
- Canale di uscita sinistro e Canale di uscita destro, tra i canali del dispositivo di uscita;
- i pulsanti «Aggiorna dispositivi», «Applica» e «Annulla».

Un dispositivo di uscita diverso da quello di ingresso aggiunge latenza; Namplivi tiene i due allineati. Un'unica interfaccia per ingresso e uscita dà la latenza più breve.

La prima volta che Namplivi apre un dispositivo di ingresso, macOS chiede l'accesso al microfono. Consentilo: senza questo accesso, il suono della chitarra non entra.

### I tasti funzione

Namplivi usa i tasti funzione: F1 per l'aiuto, F2 per rinominare, F4 per la configurazione audio, F5 per avviare il suono. Sulla maggior parte delle tastiere Mac, questi tasti regolano prima la luminosità, il volume o la riproduzione. Tieni premuto il tasto Fn, o globo, mentre premi F1 per ottenere F1.

Per non dover più tenere Fn, apri Impostazioni di Sistema, Tastiera, Scorciatoie da tastiera…, Tasti funzione, e attiva «Utilizza i tasti F1, F2, ecc. come tasti funzione standard». Fn dà allora la luminosità e il volume.

## Le scorciatoie su Mac

I tasti del Mac, menu per menu:

<!-- shortcuts-mac -->

## Le scorciatoie

<!-- shortcuts -->
