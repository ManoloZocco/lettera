/**
 * Central source of user-facing release notes.
 *
 * The newest entry must be at the top. The build's own version lives in
 * ./app-version, which the app shell loads without these notes.
 */

export type ReleaseTag = "new" | "improved" | "fixed";

export interface ReleaseHighlight {
  title: string;
  description: string;
  tag?: ReleaseTag;
}

export interface ReleaseNote {
  /** Semver string, e.g. "0.1.0". */
  version: string;
  /** ISO date, e.g. "2026-04-16". */
  date: string;
  highlights: ReleaseHighlight[];
}

/** Compares two "x.y.z" versions; a missing or non-numeric part counts as 0. */
function compareVersions(a: string, b: string): number {
  const pa = a.split(".").map((n) => parseInt(n, 10) || 0);
  const pb = b.split(".").map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const diff = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (diff !== 0) return diff;
  }
  return 0;
}

/**
 * The entries that belong to `version`: that release and the older ones.
 *
 * Notes are written before the version exists (CI assigns it on push), so a
 * build can carry entries for a release newer than itself: a local build
 * made before the version bump, for instance. Listing those under
 * "What's new in <version>" would contradict the header. When nothing
 * matches (an unknown version, like the web-dev fallback), every entry is
 * returned rather than an empty dialog.
 */
export function releaseNotesUpTo(notes: ReleaseNote[], version: string): ReleaseNote[] {
  const upTo = notes.filter((n) => compareVersions(n.version, version) <= 0);
  return upTo.length > 0 ? upTo : notes;
}

/**
 * Whether an entry was written after `lastSeen`, up to `current`. Most
 * releases change nothing a user sees and carry no entry: opening the
 * dialog for those would only repeat notes already read.
 */
export function hasNotesSince(notes: ReleaseNote[], lastSeen: string, current: string): boolean {
  return notes.some(
    (n) => compareVersions(n.version, lastSeen) > 0 && compareVersions(n.version, current) <= 0,
  );
}

export const RELEASE_NOTES: ReleaseNote[] = [
  {
    version: "0.2.94",
    date: "2026-12-27",
    highlights: [
      {
        tag: "improved",
        title: "«Salva e chiudi» salva anche i fogli senza titolo",
        description:
          "Se uscivi con un foglio senza titolo ancora da salvare, Lettera si fermava con un messaggio rosso. Ora ti mostra il foglio e apre la finestra per dargli un nome e un posto. Con Annulla resta tutto aperto.",
      },
      {
        tag: "fixed",
        title: "Il backup copia davvero tutto il vault",
        description:
          "I backup contenevano solo i testi: immagini, documenti Word, PDF e file di codice restavano fuori, anche se le impostazioni dicevano «tutto il vault». Ora ci sono tutti, tranne i file nascosti. Il primo backup può occupare molto di più; i successivi copiano solo ciò che è cambiato. Se il disco dei backup è in formato FAT o exFAT, invece, ogni backup occupa lo spazio di tutto il vault. Se qualche file non si riesce a copiare, Lettera ora ti avvisa, e i backup completi non vengono più eliminati per fare posto a quelli incompleti.",
      },
      {
        tag: "fixed",
        title: "Cerca nei file di codice si legge anche con il tema scuro",
        description:
          "Nei file di codice il testo scritto in «Cerca», «Sostituisci» e «Vai alla riga» era bianco su bianco con i temi scuri, e i pulsanti erano in inglese. Ora seguono il tema e la lingua di Lettera. Aprendo un altro file, la barra in basso mostra subito la riga e la colonna giuste, e con le card in due riquadri stretti la barra resta su una riga sola.",
      },
      {
        tag: "fixed",
        title: "Cercare nei file di codice dalla palette",
        description:
          "Con un file di codice aperto, la palette dei comandi offre anche Vai alla riga, Cerca e Cerca e sostituisci. Inoltre la ricerca non si riapre più da sola quando si passa a un altro file.",
      },
      {
        tag: "fixed",
        title: "Durante un aggiornamento non si perde testo",
        description:
          "Mentre Lettera si aggiorna nei documenti aperti non si può scrivere, perché il testo aggiunto in quel momento andrebbe perso al riavvio. Ora vale anche per quelli aperti dopo l'inizio dell'aggiornamento, per le card e per i comandi di menu e palette.",
      },
      {
        tag: "fixed",
        title: "Un ripristino non riuscito dice perché",
        description:
          "Se il file da ripristinare da un backup era in sola lettura o protetto, compariva solo «Impossibile ripristinare il file». Ora Lettera spiega che è protetto, che non è stato toccato e cosa fare.",
      },
      {
        tag: "fixed",
        title: "Mac: il salvataggio conserva i tag del Finder",
        description:
          "Salvando, un documento perdeva i tag e i permessi particolari che gli avevi dato nel Finder, e risultava creato in quel momento. Ora li conserva insieme alla data di creazione, che resta quella giusta anche su Windows.",
      },
      {
        tag: "fixed",
        title: "I file MDX restano interi",
        description:
          "Nei file .mdx, aperti come documenti, il salvataggio poteva togliere o cambiare componenti e import. Ora si aprono come codice, con i colori del Markdown, e si salvano così come li scrivi. Restano nella ricerca, nei progetti e nella sincronizzazione.",
      },
      {
        tag: "fixed",
        title: "Windows: ogni file con il suo programma",
        description:
          "Installando Lettera su Windows, il doppio clic apriva in Lettera anche i documenti Word, i file di testo e gli script .bat, che così non partivano più. Ora Lettera è il programma predefinito solo per i file Markdown; gli altri la trovano in «Apri con». Con questo aggiornamento tornano al programma che li apriva prima, o a quello previsto da Windows, tranne quelli per cui avevi scelto tu Lettera. Per aprirne altri sempre in Lettera, sceglila da «Apri con».",
      },
      {
        tag: "fixed",
        title: "Card salvate con più attenzione",
        description:
          "Con le stesse card nei due riquadri, o le card in uno e il testo nell'altro, un salvataggio poteva cancellare le modifiche dell'altro. Ora sono un documento solo: quello che cambi in uno si vede subito anche nell'altro. Se il file cambia fuori da Lettera, le card si aggiornano o ti viene chiesto cosa tenere. Un'interruzione durante il salvataggio non lascia più il file a metà, e uscendo dalle card con «Esci» restano titolo ed etichette del documento.",
      },
      {
        tag: "fixed",
        title: "Lo stesso file di codice nei due riquadri",
        description:
          "Con un file di codice o di testo semplice aperto nei due riquadri, ognuno teneva il suo testo, e tornando nell'altro il salvataggio poteva rimettere quello vecchio. Ora quello che scrivi in uno compare subito anche nell'altro.",
      },
      {
        tag: "fixed",
        title: "Anche Esci chiede se salvare",
        description:
          "Uscendo dal menu, o su Mac con ⌘Q, Lettera si chiudeva subito e le ultime modifiche non ancora salvate andavano perse. Ora chiede se salvarle, come quando chiudi la finestra.",
      },
      {
        tag: "fixed",
        title: "I file si aprono dove li hai chiesti",
        description:
          "Con lo schermo diviso, se passavi all'altro riquadro mentre un file si stava aprendo o importando, il file finiva lì. Ora si apre nel riquadro in cui l'hai chiesto. E quando scegli un risultato della ricerca nel vault, Lettera aspetta che il file sia sullo schermo prima di andare al punto trovato: con i file grandi il cursore poteva spostarsi nel documento di prima.",
      },
      {
        tag: "fixed",
        title: "Ogni vault tiene le sue impostazioni",
        description:
          "Con le impostazioni «Legate al vault», scegliere un altro vault scriveva le impostazioni in uso sopra quelle che il nuovo vault aveva già. Ora Lettera prende le sue: impostazioni, scorciatoie, snippet, preset delle card e statistiche. Un vault che non ne ha parte da quelle in uso.",
      },
      {
        tag: "fixed",
        title: "Temi scuri e contrasto elevato più curati",
        description:
          "Con i temi scuri anche gli avvisi in basso e le caselle delle liste di attività sono scuri: prima restavano bianchi. Nei blocchi di codice i nomi delle funzioni hanno il loro colore. Non compare più una cornice tagliata attorno a tutto il testo, né nei file di codice né con il contrasto elevato. Il pulsante che chiude un avviso si legge in italiano anche con un lettore di schermo.",
      },
      {
        tag: "fixed",
        title: "Ritaglio delle immagini preciso",
        description:
          "L'area di ritaglio era spostata di qualche punto rispetto alla figura: si teneva una parte un po' diversa da quella scelta. Ora combacia, e anche la cornice dell'immagine selezionata le sta attorno senza vuoti. Con un'immagine selezionata non compare più la barra del formato del testo.",
      },
      {
        tag: "fixed",
        title: "Card: esportazione e colori tutti visibili",
        description:
          "In modalità Card il riquadro «Esporta» finiva dietro la prima card e il pannello dei colori era tagliato dal bordo della colonna: ora si vedono interi. Nel riquadro c'è anche il PDF, i colori di sfondo hanno il nome nella tua lingua e, con i margini scritti a mano, non risulta più scelto «Normale».",
      },
      {
        tag: "fixed",
        title: "Modelli nella tua lingua",
        description:
          "«Da template», nella schermata iniziale, apriva documenti con i testi in inglese anche con l'app in italiano. Ora saggio, articolo, racconto, note di riunione e di ricerca sono scritti nella lingua dell'app.",
      },
      {
        tag: "fixed",
        title: "«1 risultato», non «1 risultati»",
        description:
          "Nella palette dei comandi, nella ricerca nel vault, nella schermata iniziale e negli avvisi del Cestino, quando la cosa è una sola il testo è al singolare.",
      },
      {
        tag: "fixed",
        title: "Il pallino dei documenti da salvare",
        description:
          "Le schede con modifiche non ancora salvate dovevano mostrare un pallino accanto al nome, ma era invisibile. Ora si vede.",
      },
      {
        tag: "fixed",
        title: "Aprire nell'altro riquadro un documento mai salvato",
        description:
          "Dal menu di una scheda, «Apri nell'altro pannello» non faceva niente se il documento non aveva ancora un file.",
      },
      {
        tag: "fixed",
        title: "Le parole più frequenti, contate bene",
        description:
          "Nelle statistiche l'ultima parola di un capoverso si attaccava alla prima del successivo, e «c'era» diventava «cera». Ora la punteggiatura separa le parole, e «dell'» e simili non entrano nel conto. Le percentuali hanno la virgola.",
      },
      {
        tag: "fixed",
        title: "File in ordine di grandezza, e di ieri",
        description:
          "Nella colonna dei file, «Dimensione» li metteva in ordine di nome: ora i più grandi vengono prima. Nella vista con anteprime, un file modificato ieri sera non risulta più di oggi.",
      },
      {
        tag: "fixed",
        title: "Titoli che crescono con il testo",
        description:
          "Con lo zoom o con un carattere più grande cresceva solo il testo, e un titolo poteva finire più piccolo di un paragrafo. Ora i titoli crescono in proporzione.",
      },
      {
        tag: "fixed",
        title: "Angoli delle tabelle",
        description: "Il bordo esterno era doppio e agli angoli le celle sporgevano. Ora è una linea sola, con gli angoli arrotondati.",
      },
      {
        tag: "fixed",
        title: "La finestra di benvenuto",
        description:
          "Il testo di prova usciva dal bordo del foglio, il percorso della cartella era scritto con la barra dalla parte sbagliata, e i tasti mostrati erano sempre quelli iniziali anche dopo averli cambiati.",
      },
      {
        tag: "fixed",
        title: "Pulsanti delle tabelle",
        description:
          "Con il cursore fuori dalla tabella, «Elimina riga», «Elimina colonna» ed «Elimina tabella» restavano spenti, e trascinare il «+» non aggiungeva niente. A volte anche gli altri comandi non facevano nulla. Ora agiscono sempre sulla cella sotto il puntatore.",
      },
      {
        tag: "fixed",
        title: "Note a piè di pagina nella tua lingua",
        description:
          "Il testo di una nota appena inserita era in inglese anche con l'app in italiano. Tolta dalla palette una voce, «Cambia documento…», che non faceva niente.",
      },
      {
        tag: "fixed",
        title: "Il suggerimento sui link sta sopra il link",
        description: "La scritta che dice come aprire un link partiva dalla sua metà e finiva spostata a destra. Ora è centrata.",
      },
      {
        tag: "fixed",
        title: "Aggiornamenti su Fedora",
        description:
          "Sulle versioni recenti di Fedora l'aggiornamento da dentro l'app non si installava, perché il sistema rifiuta i pacchetti senza una firma propria. Da questa versione in poi funziona. Per arrivarci, se l'aggiornamento non parte, scarica il file .rpm dalla pagina di download e installalo da lì.",
      },
    ],
  },
  {
    version: "0.2.93",
    date: "2026-12-26",
    highlights: [
      {
        tag: "new",
        title: "I documenti mai salvati tornano dopo una chiusura improvvisa",
        description:
          "Se Lettera si chiude di colpo, per un errore o perché manca la corrente, i documenti a cui non avevi ancora dato un file si riaprono all'avvio successivo. La copia sparisce quando li salvi o li chiudi. Se hai spento il salvataggio automatico, vale anche per le modifiche ai file esistenti: tornano in un documento a parte, e il file resta com'era.",
      },
      {
        tag: "improved",
        title: "Note cliccabili nelle pagine HTML",
        description:
          "Nelle pagine HTML esportate, anche da un progetto intero, il numero di una nota porta al suo testo, e da lì si torna al punto in cui è citata.",
      },
      {
        tag: "improved",
        title: "Cambiare vault mentre sei in uno spazio",
        description:
          "Prima i file dei due vault si univano su tutti i dispositivi, senza avvisare. Ora Lettera chiede se unirli o scollegarsi dallo spazio. I file sul disco restano dove sono.",
      },
      {
        tag: "fixed",
        title: "Se il disco si stacca mentre scrivi",
        description:
          "Quando un file non si può salvare, per esempio perché hai staccato il disco esterno, Lettera riprova da sola ogni 10 secondi: appena il disco torna, salva anche se non stai scrivendo. Nel frattempo tiene una copia delle modifiche, che si riapre se l'app si chiude di colpo.",
      },
      {
        tag: "fixed",
        title: "I file eliminati spariscono anche dai «Recenti»",
        description:
          "Un file spostato nel Cestino, da questo dispositivo o da un altro, restava fra i recenti e fra quelli fissati, ma non si poteva più aprire. Vale anche per i file di una cartella eliminata.",
      },
      {
        tag: "fixed",
        title: "Il ritaglio di un'immagine non si perde più",
        description:
          "In un documento mai salvato, ritagliare un'immagine non aveva effetto e non compariva nessun avviso. Ora il ritaglio resta nel documento.",
      },
      {
        tag: "fixed",
        title: "Impostazioni cambiate insieme su due dispositivi",
        description:
          "Se due dispositivi cambiavano la stessa impostazione nello stesso momento, le cifre dei due valori potevano mescolarsi: 3000 e 5000 diventavano 35000. Ora resta uno dei due valori. Vale quando entrambi i dispositivi hanno questa versione.",
      },
      {
        tag: "fixed",
        title: "Vault su un disco esterno scollegato",
        description:
          "Se il disco del vault mancava, le modifiche arrivate dagli altri dispositivi si vedevano solo dopo aver riavviato Lettera. Ora entrano nei file appena il disco torna, e la cartella vuota che a volte resta al suo posto non viene riempita.",
      },
      {
        tag: "fixed",
        title: "Il progetto compilato in Markdown non diventa un capitolo",
        description:
          "Salvato nella cartella del progetto, il file compilato entrava fra i capitoli alla compilazione successiva. Ora Lettera propone di salvarlo accanto a quella cartella.",
      },
    ],
  },
  {
    version: "0.2.92",
    date: "2026-12-25",
    highlights: [
      {
        tag: "improved",
        title: "Guardare un documento come card non lo cambia più",
        description:
          "Se entri nella Modalità Card e ne esci senza modificare niente, ritrovi il documento com'era. Prima restavano nel testo le righe di divisione fra una card e l'altra, e il file andava salvato di nuovo. Se invece lavori sulle card, le divisioni restano.",
      },
      {
        tag: "fixed",
        title: "La sincronizzazione non fa più perdere testo",
        description:
          "Se due dispositivi avevano già un file con lo stesso nome e testi diversi, collegandoli uno dei due testi veniva sostituito. Ora restano entrambi: quello di questo dispositivo diventa «nome (copia)» e Lettera ti avvisa. Se salvi mentre arriva una modifica da un altro dispositivo, le due modifiche si uniscono invece di cancellarsi. Un file spostato altrove mentre l'app era chiusa segue lo spostamento, e la versione dell'altro dispositivo resta fra le versioni del file anche se tieni la tua. Se il file è cambiato fuori da Lettera, ora te lo chiedono anche ⌘S, il salvataggio alla chiusura e le card. La cartella dei backup, i file recenti e quelli fissati non passano più da un computer all'altro. Aggiorna tutti i dispositivi che sincronizzi: uno rimasto alla versione precedente può ancora sostituire il testo degli altri.",
      },
      {
        tag: "fixed",
        title: "File e cartelle rinominati non tornano più con la sincronizzazione",
        description:
          "Un file rinominato su un dispositivo restava anche col vecchio nome sugli altri, e poi tornava dappertutto come doppione. Eliminare o rinominare una cartella non arrivava affatto. Ora gli altri dispositivi li seguono, anche nelle schede aperte.",
      },
      {
        tag: "fixed",
        title: "I preset delle card restano dopo la chiusura",
        description:
          "I preset salvati nella Modalità Card si perdevano chiudendo Lettera. Ora si ritrovano, e seguono le impostazioni nel vault se è lì che le tieni.",
      },
      {
        tag: "fixed",
        title: "La Modalità Card non toglie più titolo ed etichette dal file",
        description:
          "Passando alle card, dalla testata del file sparivano le voci che non riguardano le card, come il titolo o le etichette. Ora restano, anche quando torni al documento. Se la testata ha un errore, Lettera te lo dice invece di perderla.",
      },
      {
        tag: "fixed",
        title: "«Metti in evidenza» su più file non toglie quelli già in evidenza",
        description:
          "Scegliendo più file nell'elenco, quelli che erano già in evidenza ne uscivano. Ora restano, e si aggiungono gli altri.",
      },
      {
        tag: "fixed",
        title: "Un file nuovo senza estensione è un documento",
        description:
          "Creando un file dall'elenco con un nome come «appunti» nasceva un file senza estensione, aperto come testo semplice. Ora diventa «appunti.md».",
      },
      {
        tag: "fixed",
        title: "Il controllo ortografico spento resta spento",
        description:
          "Scegliendo «Disattivato» nella barra di stato, dopo mezz'ora o alla riapertura Lettera riconosceva la lingua del testo e lo riaccendeva. Ora torna solo se lo scegli tu.",
      },
      {
        tag: "fixed",
        title: "«Crea progetto» non riscrive più un progetto rovinato",
        description:
          "Se il file lettera.json non si leggeva, creare il progetto lo rifaceva da capo e si perdevano l'ordine e i titoli dei capitoli. Ora resta com'è e Lettera lo dice.",
      },
      {
        tag: "fixed",
        title: "Il progetto in un solo file Markdown tiene insieme note e immagini",
        description:
          "Compilando in Markdown, le note con lo stesso numero di capitoli diversi si confondevano, le immagini dei capitoli in una sottocartella non si trovavano più e l'intestazione di ogni file finiva in mezzo al testo. Ora le note si rinumerano, le immagini puntano al posto giusto e le intestazioni restano fuori.",
      },
      {
        tag: "fixed",
        title: "Il Pomodoro non si azzera più cambiando scheda",
        description:
          "Passando a un file di codice o alla schermata iniziale il conto si perdeva. Ora va avanti, e la notifica arriva lo stesso. Dal pannello, poi, una sessione di più di 90 minuti non torna a 90, e con una durata di zero nel file delle impostazioni le fasi non si susseguono senza sosta.",
      },
      {
        tag: "fixed",
        title: "Il mixer dice se una variante di un suono non si scarica",
        description:
          "Scegliendo un'altra variante di un suono ambientale non si vedeva né lo scaricamento né l'errore, se non riusciva. Ora si vedono entrambi, e intanto resta il suono di prima.",
      },
    ],
  },
  {
    version: "0.2.91",
    date: "2026-12-24",
    highlights: [
      {
        tag: "improved",
        title: "L'esportazione in Word e ODT è stata riscritta",
        description:
          "I file DOCX e ODT, anche quelli compilati da un progetto, li prepara un motore nuovo. L'aspetto dei documenti non cambia. Si corregge anche un difetto: un ODT con certe emoji poteva uscire rovinato e non aprirsi.",
      },
      {
        tag: "improved",
        title: "Documenti lunghi più rapidi da aprire e da salvare",
        description:
          "I file Markdown li legge e li scrive un motore nuovo: un romanzo si apre in meno di metà del tempo e il salvataggio automatico non interrompe la scrittura. I file restano uguali a prima.",
      },
      {
        tag: "fixed",
        title: "Un file rinominato dall'elenco non perde più l'estensione",
        description:
          "Scrivendo «Capitolo 1.2» al posto di «Capitolo 1.md», il file restava senza «.md» e usciva dai backup e dalla sincronizzazione senza avvisare. Ora tiene la sua estensione; per cambiarla basta scrivere quella nuova, per esempio «Capitolo 1.txt».",
      },
      {
        tag: "fixed",
        title: "Il primo backup parte anche in una cartella appena scelta",
        description:
          "Se la cartella dei backup era lontana dal vault, per esempio su un altro disco, Lettera non riusciva a crearci il primo backup e avvisava che il backup era interrotto. Ora funziona con qualunque cartella: se avevi visto quell'avviso, controlla nelle impostazioni che i backup ora ci siano.",
      },
      {
        tag: "fixed",
        title: "I backup di un vault non si svuotano più",
        description:
          "Quando due backup partivano nello stesso minuto, per esempio riaprendo subito Lettera o cambiando l'intervallo nelle impostazioni, i file non modificati restavano vuoti in quel backup e in quelli precedenti. Ora non succede, e i file rimasti vuoti tornano interi dal backup successivo. I backup più vecchi già svuotati non si possono recuperare: i file del vault non sono mai stati toccati. «Ripristina» si rifiuta di usarli, invece di mettere un file vuoto al posto di quello buono, e ora rimette a posto anche i testi con codifiche diverse da UTF-8 e i file salvati proprio durante il backup. Inoltre una cartella dei backup dentro il vault non finisce più nei backup stessi, e una sottocartella che Lettera non può leggere non ferma più il backup di tutto il resto.",
      },
      {
        tag: "fixed",
        title: "Rinominare o spostare un file non ne cancella un altro",
        description:
          "Dando a un file il nome di uno che c'è già, o spostandolo in una cartella che ne ha uno uguale, l'altro file andava perso. Ora Lettera avvisa e non tocca nulla. Rinominando una scheda, un titolo come «Capitolo 1.2» resta intero, si possono cambiare solo le maiuscole, una barra nel nome («Cap. 1/2») diventa un trattino invece di spostare il file, e i file recenti e preferiti seguono il nuovo nome.",
      },
      {
        tag: "fixed",
        title: "Un'immagine che non si può copiare non resta un mistero",
        description:
          "Se il file di un'immagine scelta dal computer non si può leggere o copiare accanto al documento, ora un avviso lo dice e spiega perché. Prima non succedeva niente.",
      },
      {
        tag: "fixed",
        title: "Le scorciatoie scambiate funzionano davvero",
        description:
          "Scambiando i tasti di due comandi, per esempio Grassetto e Tavolozza comandi, nell'editor restavano quelli di prima. Ora valgono subito, e i vecchi tasti si liberano. Ripristinando una scorciatoia scambiata torna a posto anche l'altra, e non si può più assegnare per sbaglio un tasto che serve a scrivere, come Backspace o una lettera con Maiusc.",
      },
      {
        tag: "fixed",
        title: "Duplicare, cestinare e aprire file dalla barra laterale",
        description:
          "«Duplica» funziona anche con le immagini e con i testi non UTF-8. Un file messo nel Cestino chiude la sua scheda, che prima poteva ricrearlo alla prima modifica; se ha modifiche non salvate resta aperta come documento senza titolo. Su un disco senza Cestino, come certe cartelle di rete, il file spariva per sempre mentre Lettera diceva di averlo cestinato: ora chiede prima. Le cartelle molto annidate non sembrano più vuote.",
      },
      {
        tag: "fixed",
        title: "«Trova e sostituisci» non rovina più il testo",
        description:
          "Sostituendo una parola all'inizio di un paragrafo, il paragrafo si univa a quello prima. Ora non succede, e il testo nuovo entra com'è scritto e con lo stile di quello vecchio. «Sostituisci tutto» con il campo vuoto cancella le parole trovate, «Parola intera» riconosce le lettere accentate e certe espressioni regolari non bloccano più l'app.",
      },
      {
        tag: "fixed",
        title: "La ricerca nella cartella porta al punto giusto",
        description:
          "Un clic su un risultato seleziona proprio la parola trovata, e non un paragrafo lontano. L'evidenziazione non slitta più con gli accenti e le emoji, e «Parola intera» vale anche accanto a virgolette e segni.",
      },
      {
        tag: "fixed",
        title: "Salvataggi al sicuro mentre rinomini o chiudi",
        description:
          "Rinominare, spostare o eliminare un file durante un salvataggio non fa più ricomparire quello vecchio, e «Salva e chiudi» conserva anche ciò che scrivi mentre il salvataggio è in corso.",
      },
      {
        tag: "fixed",
        title: "Due riquadri sullo stesso file, senza perdere modifiche",
        description:
          "Con un file aperto come testo in un riquadro e come sorgente nell'altro, chiudere la vista divisa o aprire l'anteprima poteva far sparire la copia con modifiche non salvate. Ora quella scheda resta aperta. I file come «.gitignore» hanno il loro nome nella scheda invece di «Senza titolo».",
      },
      {
        tag: "fixed",
        title: "Un file modificato altrove non viene sovrascritto",
        description:
          "Se un altro programma o la sincronizzazione cambiavano un file proprio mentre Lettera lo apriva, la scheda teneva il testo vecchio e il salvataggio successivo cancellava quello nuovo. Ora Lettera se ne accorge, anche se il file rimesso ha una data più vecchia. «Salva con nome» sopra un file già aperto aggiorna le altre schede, e ciò che lì non era salvato resta in un documento senza titolo. Un doppio clic su un file lento non apre più due schede uguali.",
      },
      {
        tag: "fixed",
        title: "Immagini con accenti, spazi o simboli nel percorso",
        description:
          "Nei Markdown scritti con altri programmi, un'immagine in una cartella come «Perché» o con «&» nel nome non si vedeva. Ora si vede, e il suo indirizzo nel file resta com'era.",
      },
      {
        tag: "fixed",
        title: "Riaprendo un file ritrovi esattamente ciò che avevi scritto",
        description:
          "Una parola fra i segni di minore e maggiore, come «<nome>», spariva alla riapertura, e un grassetto attaccato a un'altra parola mostrava i suoi asterischi. Un documento che cominciava con una parola sottolineata si riapriva su una riga sola. Ora testo, titoli, celle di tabella e descrizioni delle immagini tornano come li hai lasciati, senza righe vuote in più sopra le immagini o in fondo al codice.",
      },
      {
        tag: "fixed",
        title: "Gli snippet restano nella frase",
        description:
          "Uno snippet espanso a metà di una riga spezzava il paragrafo in due. Ora le sue parole entrano nella frase, e solo un titolo o un elenco vanno a capo. In un blocco di codice il testo resta com'è scritto.",
      },
      {
        tag: "fixed",
        title: "«Trasforma in» senza perdere righe",
        description:
          "Un blocco di codice trasformato in paragrafo o in elenco perdeva gli a capo al salvataggio: ora restano. E scegliere il tipo di elenco che c'è già non porta più una voce annidata fuori dal suo posto.",
      },
      {
        tag: "fixed",
        title: "Virgolette giuste dopo un apostrofo o un trattino",
        description:
          "Scrivendo «l'\"arco\"» la prima virgoletta usciva chiusa invece che aperta. Succedeva anche dopo un trattino lungo, un asterisco o un a capo con Maiusc+Invio, dove non funzionavano nemmeno il grassetto e il corsivo scritti in Markdown.",
      },
      {
        tag: "improved",
        title: "Un'attività si scrive anche con «- [ ]»",
        description:
          "È la forma del Markdown: prima restava un punto elenco con le parentesi quadre. Con «- [x]» l'attività nasce già completata.",
      },
      {
        tag: "fixed",
        title: "Copia e incolla nelle tabelle con celle unite",
        description:
          "Se una cella ne univa due in verticale, i valori incollati finivano in quella accanto e la riga sotto poteva non selezionarsi. Incollando una colonna da un foglio di calcolo, una casella vuota non fa più salire quelle sotto.",
      },
      {
        tag: "fixed",
        title: "Le parole scritte dopo mezzanotte contano per il giorno giusto",
        description:
          "Le statistiche seguivano l'ora di Greenwich: in Italia ciò che scrivevi nella prima ora o due del giorno finiva in quello prima. Ora vale il tuo calendario, anche per i giorni di fila.",
      },
      {
        tag: "fixed",
        title: "Un backup rovinato non nasconde gli altri",
        description:
          "Se l'elenco dei file di un backup era illeggibile, le Impostazioni non mostravano più nessuna copia da ripristinare. Ora le altre restano, e un file che manca dalla copia precedente si copia di nuovo.",
      },
      {
        tag: "fixed",
        title: "Incollare non cambia più nomi di file, link e codice",
        description:
          "Un nome come «relazione_finale.txt» diventava una formula, e un link incollato da una pagina poteva perdere il suo indirizzo e portare alla pagina iniziale del sito. Ora restano come sono, e così il codice. «Incolla senza formattazione» dentro una parola in grassetto prende il grassetto.",
      },
      {
        tag: "fixed",
        title: "Tabelle con i bordi nel PDF del progetto",
        description:
          "Compilando un progetto in PDF o in HTML, le tabelle uscivano senza bordi e le attività e le note senza il loro aspetto. In HTML anche i riquadri e le colonne perdevano la forma. Ora il documento compilato ha lo stesso aspetto della stampa, e il PDF usa davvero il carattere scelto: Literata, Inter e gli altri inclusi in Lettera diventavano Georgia.",
      },
      {
        tag: "fixed",
        title: "Messa a fuoco della frase giusta",
        description:
          "Nei paragrafi con un a capo forzato o una variabile, la modalità che illumina la frase in corso si spostava di qualche carattere. Ora segue la frase con precisione.",
      },
      {
        tag: "fixed",
        title: "Rumori ambientali senza scatti",
        description:
          "Il rumore marrone aveva un piccolo scatto ogni venti secondi, dove il suono ricomincia. Ora il giro si chiude senza che si senta.",
      },
      {
        tag: "fixed",
        title: "Tab e Backspace negli elenchi e nel codice",
        description:
          "Backspace sul primo punto di un elenco subito dopo un elenco di attività non lo fonde più con l'ultima attività, e ⇧Tab non fa più rientrare le voci successive né cancella una variabile o una nota a inizio riga. Tab con una selezione che va oltre un blocco di codice non trasforma più in codice i paragrafi.",
      },
      {
        title: "Le note a piè di pagina restano legate al loro richiamo",
        description:
          "Copiando e incollando un testo con più note, o riaprendo un documento non ancora salvato, i richiami perdevano la loro nota: alla prima modifica diventavano tutti «1», anche nel file.",
        tag: "fixed",
      },
      {
        title: "Una pagina HTML esportata si apre ovunque",
        description:
          "Le immagini del documento sono dentro la pagina, che quindi si può spostare o mandare a qualcuno: prima, fuori da Lettera, non si vedevano. La pagina dichiara anche la lingua in cui scrivi, non sempre l'inglese, e se l'esportazione non riesce Lettera lo dice.",
        tag: "fixed",
      },
      {
        title: "Le tabelle dentro le tabelle non si raddoppiano",
        description:
          "Salvando un documento con una tabella dentro la cella di un'altra, come in certi file di Word, il testo della tabella interna finiva due volte nel file. Ora c'è una volta sola, una riga di testo per ogni riga della tabella.",
        tag: "fixed",
      },
      {
        tag: "fixed",
        title: "Macchina da scrivere: il clic non sposta più la pagina",
        description:
          "Con «Centra al click» spento, la pagina si centrava lo stesso a ogni clic nel testo. Ora resta ferma, e torna alla sua altezza quando riprendi a scrivere.",
      },
    ],
  },
  {
    version: "0.2.90",
    date: "2026-12-23",
    highlights: [
      {
        tag: "improved",
        title: "I documenti Word, ODT e RTF si importano senza perdere pezzi",
        description:
          "L'importazione è stata riscritta e conserva ciò che prima in vari casi si perdeva: tabelle, anche con celle unite, elenchi numerati e annidati, note, testo sottolineato e barrato, apici e pedici. Le immagini si vedono subito, anche se il nome del file ha spazi o accenti, e importare un altro file con lo stesso nome non sostituisce più le immagini del primo. Se qualcosa non si può tenere, Lettera ti dice che cosa; se il file è protetto da una password, te lo dice con un messaggio chiaro.",
      },
      {
        tag: "fixed",
        title: "Un documento importato porta il nome del suo file",
        description:
          "La scheda di un documento importato si chiamava «Senza titolo», e con più file importati non si capiva quale fosse quale. Ora mostra il nome del file di partenza, lo stesso che Lettera propone quando lo salvi.",
      },
      {
        tag: "fixed",
        title: "Con due dispositivi le parole si contano una volta sola",
        description:
          "Con la sincronizzazione attiva, a ogni scambio le parole dell'altro dispositivo si sommavano di nuovo, e il totale cresceva da solo. Ora ogni dispositivo tiene il proprio conto e il totale del giorno è la somma dei due. Aggiorna Lettera su tutti i tuoi dispositivi: finché uno resta alla versione vecchia, le sue statistiche non arrivano sugli altri. I numeri già gonfiati restano come sono.",
      },
      {
        tag: "fixed",
        title: "Le statistiche più vecchie di un anno restano intere",
        description:
          "Dopo un anno i giorni confluiscono nel totale del loro mese, ma vi entravano solo i primi e le parole degli altri andavano perse. Ora ogni mese si somma tutto insieme.",
      },
      {
        tag: "fixed",
        title: "Nel backup ogni documento ha la sua copia",
        description:
          "Due documenti mai salvati con lo stesso titolo finivano nello stesso file del backup, e restava solo il secondo. Poteva succedere anche con file aperti da cartelle diverse e con nomi simili. Ora ogni copia ha un nome suo.",
      },
      {
        tag: "fixed",
        title: "Un file delle impostazioni rovinato non fa più dimenticare il vault",
        description:
          "Se il file delle impostazioni non si leggeva più, per esempio dopo uno spegnimento improvviso durante il salvataggio, Lettera lo riscriveva da capo e il vault andava scelto di nuovo. Ora il salvataggio non lascia mai il file a metà, un solo valore sbagliato non cancella gli altri, e un file illeggibile viene messo da parte invece che riscritto.",
      },
      {
        tag: "fixed",
        title: "Importare le impostazioni non cambia più il vault",
        description:
          "Un file di impostazioni esportato da un altro computer portava con sé anche il percorso del vault di quel computer, che qui poteva non esistere. Ora il vault resta quello che hai scelto. E un file esportato da una versione di prima del mixer conserva il suono d'ambiente, che prima andava perso.",
      },
      {
        tag: "fixed",
        title: "Il suggerimento del vault, una volta chiuso, resta chiuso",
        description:
          "Il riquadro della schermata iniziale che propone di scegliere un vault tornava a ogni riavvio anche dopo averlo chiuso.",
      },
      {
        tag: "fixed",
        title: "Ripristinare le impostazioni non fa più dimenticare il vault",
        description:
          "«Ripristina predefiniti» toglieva anche la cartella del vault, che andava scelta di nuovo. Ora restano il vault, i file recenti e quelli fissati, e tornano ai valori iniziali solo le preferenze.",
      },
    ],
  },
  {
    version: "0.2.89",
    date: "2026-12-21",
    highlights: [
      {
        tag: "fixed",
        title: "La Modalità Card non perde più le ultime modifiche",
        description:
          "Se uscivi dalla Modalità Card, o passavi a un'altra scheda, entro due secondi dall'ultima modifica, quella modifica spariva. Ora resta. Due documenti a card aperti uno accanto all'altro mantengono ciascuno il proprio aspetto: prima uno prendeva colori, caratteri e formato dell'altro. E se cambi scheda mentre un documento diventa a card, il testo resta il suo.",
      },
      {
        tag: "fixed",
        title: "Le immagini finiscono nel documento giusto",
        description:
          "Se passavi a un'altra scheda mentre Lettera salvava un'immagine incollata, trascinata, ritagliata o scaricata, l'immagine poteva comparire nell'altro documento. Ora arriva sempre in quello in cui l'hai messa, nel punto in cui l'hai messa, e il suo file va nella cartella assets di quel documento. Se annulli mentre un'immagine si sta scaricando, non viene più inserita.",
      },
      {
        tag: "fixed",
        title: "Anteprima Markdown e cronologia delle versioni più sicure",
        description:
          "Le parole scritte mentre l'anteprima Markdown si apre o si chiude non vanno più perse. Nella cronologia delle versioni, cambiare scheda mentre confermi un ripristino non mescola più i testi di due documenti. E ripristinare un documento a card ora funziona: prima Lettera diceva di averlo fatto, ma le card restavano com'erano.",
      },
      {
        tag: "fixed",
        title: "Quello che scrivi mentre un file si aggiorna dal disco resta",
        description:
          "Quando un'altra app modifica un documento aperto, Lettera ne ricarica il testo. Se nel frattempo avevi ricominciato a scrivere, quelle parole sparivano. Ora restano, e Lettera ti chiede quale versione tenere.",
      },
    ],
  },
  {
    version: "0.2.88",
    date: "2026-12-21",
    highlights: [
      {
        tag: "fixed",
        title: "Cambiare scheda durante un salvataggio non mescola più i testi",
        description:
          "Se passavi a un'altra scheda proprio mentre Lettera salvava, il testo di una poteva finire nell'altra e, in certi casi, anche nel suo file. Succedeva di rado, più facilmente con un disco lento o quando il file era stato cambiato da un'altra app. Ora ogni salvataggio segue la scheda da cui è partito, anche con «Salva con nome». Lo stesso vale quando rinomini un file dalla barra delle schede o ripristini una versione dalla cronologia.",
      },
      {
        tag: "fixed",
        title: "Le parole scritte durante un salvataggio vengono salvate",
        description:
          "Quello che scrivevi mentre il file veniva scritto su disco risultava già salvato, ma nel file non c'era: chiudendo subito dopo andava perso. Ora la scheda resta segnata come da salvare e Lettera la salva di nuovo alla pausa successiva.",
      },
    ],
  },
  {
    version: "0.2.87",
    date: "2026-12-21",
    highlights: [
      {
        tag: "fixed",
        title: "Tornando su una scheda non ricompare più il testo vecchio",
        description:
          "Con lo stesso file aperto nei due riquadri, passare da una scheda all'altra poteva riportare una versione vecchia del testo, e il primo tasto la sostituiva a quella nuova. Se cambiavi scheda subito dopo aver scritto, il testo del file condiviso poteva prendere il posto di quello della scheda che lasciavi. Una versione vecchia poteva tornare anche con un riquadro solo, dopo aver aperto un'immagine o un file di codice. Ora la scheda si riapre con l'ultimo testo che ci hai scritto.",
      },
      {
        tag: "fixed",
        title: "Un file con modifiche non salvate si apre uguale nell'altro riquadro",
        description:
          "Se aprivi nell'altro riquadro un file che stavi modificando, Lettera lo rileggeva dal disco e le modifiche non ancora salvate sparivano da tutti e due i lati. Ora il secondo riquadro parte dal testo che hai davanti.",
      },
    ],
  },
  {
    version: "0.2.86",
    date: "2026-12-20",
    highlights: [
      {
        tag: "fixed",
        title: "Una nota citata due volte resta una nota sola",
        description:
          "Se citavi la stessa nota in due punti del testo, alla prima modifica la seconda citazione prendeva un numero nuovo e la nota si spostava lì: nel file salvato la prima citazione restava senza nota, e riaprendolo compariva come testo. Ora tutte le citazioni di una nota hanno lo stesso numero, come già nelle esportazioni Word e OpenDocument.",
      },
    ],
  },
  {
    version: "0.2.85",
    date: "2026-12-15",
    highlights: [
      {
        tag: "improved",
        title: "Una finestra sola, bianca come la pagina",
        description:
          "La barra in alto, la barra di stato e la barra laterale non hanno più un fondo grigio: sono dello stesso colore della pagina, e i pallini della finestra stanno direttamente sul foglio. La barra laterale è separata dal testo da un filo sottile che sfuma verso l'alto e verso il basso. In fondo alla pagina il testo sfuma invece di tagliarsi contro la barra di stato, e con la finestra stretta i due gruppi della barra di stato non si toccano più.",
      },
    ],
  },
  {
    version: "0.2.84",
    date: "2026-12-15",
    highlights: [
      {
        tag: "improved",
        title: "Barre della finestra in ordine",
        description:
          "I tre pallini della finestra stavano qualche pixel più in basso delle icone accanto: ora tutto quello che c'è nella barra in alto sta sulla stessa linea. Le due barre lasciano lo stesso spazio dai bordi della finestra, a sinistra e a destra, e in ciascuna barra gli spazi tra un gruppo e l'altro sono tutti uguali. Nella barra in basso i separatori sono linee sottili, ci sono tra tutti i gruppi e non solo tra alcuni, e lo zoom non ha più un riquadro grigio tutto suo.",
      },
    ],
  },
  {
    version: "0.2.83",
    date: "2026-12-15",
    highlights: [
      {
        tag: "fixed",
        title: "«Novità» si apre solo quando c'è qualcosa di nuovo",
        description:
          "Dopo ogni aggiornamento la finestra «Novità» si apriva da sola, anche quando la versione nuova non cambiava niente che si vede, e il titolo indicava una versione diversa da quella delle note sotto. Ora si apre solo se ci sono novità che non hai ancora letto, e il titolo nomina la versione a cui appartengono.",
      },
    ],
  },
  {
    version: "0.2.80",
    date: "2026-12-15",
    highlights: [
      {
        tag: "fixed",
        title: "Librerie aggiornate per la sicurezza",
        description:
          "Alcune librerie su cui si appoggia Lettera avevano difetti di sicurezza noti, già corretti dai loro autori: quelle che leggono i dati JSON e l'XML, le connessioni di rete degli aggiornamenti e della sincronizzazione, l'elenco dei certificati di cui fidarsi. Ora Lettera usa le versioni corrette. Non cambia niente nel modo di usarla.",
      },
    ],
  },
  {
    version: "0.2.78",
    date: "2026-12-13",
    highlights: [
      {
        tag: "improved",
        title: "Nomi più chiari nella barra laterale e nella ricerca",
        description:
          "Alcune parole indicavano due cose diverse. In fondo a un callout ora compare «Invio per uscire dal callout», perché «riquadro» resta il nome delle due metà della finestra divisa. La vista della barra laterale che mostra i file con un'anteprima si chiama «Vista con anteprime», anche nelle Impostazioni, perché «card» resta la Modalità Card. La ricerca in tutti i file dice «Cerca nella cartella…», che è dove cerca davvero.",
      },
    ],
  },
  {
    version: "0.2.77",
    date: "2026-12-12",
    highlights: [
      {
        tag: "improved",
        title: "I documenti lunghi si aprono prima",
        description:
          "Un romanzo da 150 mila parole si apre in meno di un secondo invece di 1,3. Note a piè di pagina e colonne venivano cercate nel resto del documento a ogni paragrafo, e più il testo era lungo più l'apertura rallentava.",
      },
      {
        tag: "improved",
        title: "Scrivere nei testi lunghi non dà più scatti",
        description:
          "Nei documenti molto lunghi, mentre scrivevi, la pagina si fermava per un attimo ogni due secondi per il salvataggio automatico. Ora Lettera prepara solo i paragrafi cambiati e salva quando fai una pausa, come promettono le Impostazioni (al più tardi dopo 30 secondi). Dopo aver scritto usa anche meno memoria.",
      },
      {
        tag: "improved",
        title: "Le Impostazioni pesano solo quando le usi",
        description:
          "La finestra delle Impostazioni non resta più pronta in memoria dall'avvio: si crea quando la apri. Finché non la apri Lettera occupa circa 50 MB in meno. La finestra compare già disegnata, senza un istante vuoto.",
      },
    ],
  },
  {
    version: "0.2.76",
    date: "2026-12-08",
    highlights: [
      {
        tag: "fixed",
        title: "Il testo incollato dal web prende i colori di Lettera",
        description:
          "Il testo copiato da una pagina web, per esempio da una risposta di Gemini, si portava dietro il colore della pagina. Su una card con lo sfondo nero restava scuro e spariva, e lo stesso succedeva nel foglio con un tema scuro. Ora quando incolli Lettera tiene grassetto, corsivo, link ed elenchi ma lascia perdere i colori della pagina, così il testo si adatta allo sfondo come quello che scrivi tu. I colori che hai scelto in Lettera restano quando copi e incolli da una card all'altra, e le evidenziazioni restano sempre.",
      },
    ],
  },
  {
    version: "0.2.75",
    date: "2026-12-02",
    highlights: [
      {
        tag: "improved",
        title: "Puoi scrivere appena compare la finestra",
        description:
          "Le lettere che premi mentre Lettera si sta ancora aprendo non vanno più perse: compaiono nel foglio, nell'ordine in cui le hai digitate, appena l'editor è pronto. Prima, sul foglio bianco, si perdevano i tasti premuti nel primo mezzo secondo, a volte anche quelli subito dopo la comparsa del cursore.",
      },
      {
        tag: "fixed",
        title: "Niente lampo bianco all'apertura",
        description:
          "Con il tema scuro la finestra mostrava per un istante uno sfondo bianco prima dei colori giusti. Ora ha il tema dell'ultima sessione fin dal primo fotogramma.",
      },
      {
        tag: "fixed",
        title: "I file di codice si aprono con il cursore nel testo",
        description: "Aprendo un file di codice dal Finder serviva un clic prima di poter scrivere. Ora il cursore è già nel testo.",
      },
      {
        tag: "new",
        title: "Chiudere la finestra lascia Lettera nel Dock",
        description:
          "Sul Mac, come nelle altre app, chiudere la finestra non chiude più Lettera. Un clic sull'icona nel Dock la riapre quasi subito, nello stato di un avvio nuovo. Per uscire premi ⌘Q.",
      },
    ],
  },
  {
    version: "0.2.74",
    date: "2026-12-01",
    highlights: [
      {
        tag: "fixed",
        title: "Tab scrive una tabulazione",
        description:
          "Nel testo il tasto Tab non scriveva niente: spostava il cursore sui pulsanti dell'interfaccia. Ora scrive una tabulazione, come in ogni editor di testo, e Maiusc+Tab la toglie. La tabulazione resta nel file e c'è ancora quando lo riapri. Negli elenchi Tab sposta la voce più in dentro, nelle tabelle passa alla cella dopo e nei blocchi di codice fa rientrare la riga. Per uscire dal testo con la tastiera premi Esc e poi Tab.",
      },
    ],
  },
  {
    version: "0.2.70",
    date: "2026-11-29",
    highlights: [
      {
        tag: "fixed",
        title: "Nel foglio diviso non sparisce più uno spazio",
        description:
          "Con lo stesso documento aperto nei due riquadri, scrivendo in uno dei due a volte spariva uno spazio («On theleft»), o l'ultima lettera battuta. Il salvataggio automatico dell'altro riquadro salvava la sua copia, rimasta indietro di un attimo, e la rimetteva in quello dove stavi scrivendo. Ora salva solo il riquadro in cui scrivi.",
      },
      {
        tag: "fixed",
        title: "Il Focus sulla frase non spegne quella appena finita",
        description:
          "Con il Focus sulla frase, se il cursore stava subito dopo il punto finale di un paragrafo, la frase appena scritta si spegneva insieme al resto. Ora resta accesa finché non scrivi lo spazio che apre la frase dopo.",
      },
      {
        tag: "improved",
        title: "Il Focus resta acceso anche fuori dal testo",
        description:
          "Con il Focus, aprire un menu della barra di stato, la barra laterale o le Impostazioni spegneva tutto il foglio, finché non cliccavi di nuovo nella pagina. Ora resta acceso il pezzo dove hai lasciato il cursore.",
      },
      {
        tag: "fixed",
        title: "Senza distrazioni, anche dal menu della barra di stato",
        description:
          "Scegliendo Senza distrazioni dalla barra di stato, la barra restava visibile finché non cliccavi nella pagina. Ora, dopo aver scelto una modalità, il cursore torna nel testo e la barra si nasconde.",
      },
      {
        tag: "new",
        title: "Formula e diagramma dalla tavolozza dei comandi",
        description:
          "Nella tavolozza dei comandi (⌘K) ci sono ora «Formula» e «Diagramma Mermaid», come nel menu Inserisci.",
      },
      {
        tag: "fixed",
        title: "Le parole di oggi crescono anche nella barra laterale",
        description:
          "Nelle statistiche della barra laterale le parole di oggi si aggiornavano solo una volta al minuto, mentre la barra di stato le contava subito. Ora le due cifre vanno insieme.",
      },
      {
        tag: "fixed",
        title: "Scorciatoie da Mac nella tavolozza",
        description:
          "Su Mac la tavolozza dei comandi mostrava le scorciatoie con Ctrl e Shift. Ora le scrive come le vedi sulla tastiera, per esempio ⇧⌘M.",
      },
    ],
  },
  {
    version: "0.2.69",
    date: "2026-11-28",
    highlights: [
      {
        tag: "improved",
        title: "I tasti suonano anche quando risalgono",
        description:
          "Con Cherry MX Brown e Cherry MX Black ogni tasto fa due suoni, come su una tastiera vera: il colpo quando scende e lo scatto quando lo lasci, nel momento in cui lo lasci. Prima il Brown suonava lo scatto sempre un decimo di secondo dopo il colpo, anche con il tasto ancora giù, e il Black non lo suonava affatto. Con il Black, Backspace, Invio e Maiuscolo destro non suonano più due volte di fila.",
      },
      {
        tag: "improved",
        title: "Due tastiere, con il loro nome",
        description:
          "Fra i suoni di digitazione restano Cherry MX Brown e Cherry MX Black, che nelle Impostazioni si chiamava solo «Cherry MX». La Topre non c'è più: chi la usava ora sente la Brown.",
      },
    ],
  },
  {
    version: "0.2.68",
    date: "2026-11-28",
    highlights: [
      {
        tag: "fixed",
        title: "Il primo mezzo secondo di un documento appena aperto",
        description:
          "All'avvio, alla prima apertura dopo aver chiuso tutte le schede e nel secondo riquadro della vista divisa, Lettera leggeva il documento due volte: quello che scrivevi nel primo mezzo secondo spariva, il cursore tornava all'inizio e un clic in quel momento andava perso. Ora il documento si legge una volta sola.",
      },
    ],
  },
  {
    version: "0.2.67",
    date: "2026-11-28",
    highlights: [
      {
        tag: "fixed",
        title: "Librerie aggiornate, con le loro correzioni di sicurezza",
        description:
          "Lettera usa le versioni nuove delle librerie che puliscono il testo incollato o importato, che creano il PDF delle schede, che disegnano i diagrammi e che scaricano e installano gli aggiornamenti. Contengono le correzioni di sicurezza uscite negli ultimi mesi; il modo di usare Lettera non cambia.",
      },
    ],
  },
  {
    version: "0.2.66",
    date: "2026-11-28",
    highlights: [
      {
        tag: "improved",
        title: "Più sinonimi in italiano",
        description:
          "Il thesaurus unisce ai sinonimi del Wikizionario quelli del thesaurus italiano di LibreOffice, curato da LibreItalia: circa 7.000 parole che non ne avevano ora ne hanno, e altre 18.000 ne guadagnano. Finora restava fuori perché la sua licenza, la GPL 3, chiede che anche il codice di Lettera sia pubblico.",
      },
    ],
  },
  {
    version: "0.2.65",
    date: "2026-11-28",
    highlights: [
      {
        tag: "new",
        title: "Lettera è software libero",
        description:
          "Il codice di Lettera è pubblico su GitHub, con licenza GNU GPL 3.0 o successiva: puoi leggerlo, compilarlo e modificarlo, e chi ne distribuisce una versione modificata deve condividerla con la stessa licenza. Aggiornamenti, installer e suoni d'ambiente arrivano ora dallo stesso repository. In Impostazioni › Informazioni trovi il link al codice sorgente e la licenza, che prima era indicata per errore come MIT.",
      },
    ],
  },
  {
    version: "0.2.64",
    date: "2026-11-11",
    highlights: [
      {
        tag: "fixed",
        title: "Le formule nel PDF di Compila come nell'editor",
        description:
          "Nel PDF del manoscritto le formule perdevano l'allineamento dei sistemi di equazioni, le cornici dei risultati e le linee delle tabelle, ed erano più piccole e con un altro carattere. Ora sono disegnate come nell'editor, e una formula più larga della colonna viene rimpicciolita quanto basta per starci.",
      },
    ],
  },
  {
    version: "0.2.63",
    date: "2026-11-11",
    highlights: [
      {
        tag: "fixed",
        title: "Le formule lunghe restano nella pagina",
        description:
          "Una formula più larga della colonna di testo (una tabella, un sistema di equazioni con i commenti a fianco) usciva dal riquadro da entrambi i lati, finiva sopra i margini e la sua parte iniziale non si poteva leggere. Ora comincia dal bordo sinistro del riquadro, che scorre di lato, e quando stampi o esporti in PDF un documento viene rimpicciolita quanto basta per stare nella pagina.",
      },
    ],
  },
  {
    version: "0.2.62",
    date: "2026-11-09",
    highlights: [
      {
        tag: "improved",
        title: "Uscire da una citazione con la tastiera",
        description:
          "Come per i riquadri: sulla riga vuota in fondo a una citazione compare «Invio per uscire dalla citazione», e un Invio porta il cursore subito sotto senza lasciare righe vuote. Da qualunque riga della citazione, ⌘↩ fa lo stesso.",
      },
    ],
  },
  {
    version: "0.2.61",
    date: "2026-11-09",
    highlights: [
      {
        tag: "improved",
        title: "Uscire da un riquadro con la tastiera",
        description:
          "Sulla riga vuota in fondo a un riquadro (nota, avviso, errore…) compare «Invio per uscire dal riquadro»: un Invio porta il cursore subito sotto, senza lasciare righe vuote. Da qualunque riga del riquadro, ⌘↩ fa lo stesso.",
      },
      {
        tag: "fixed",
        title: "⌘⇧C toglie qualunque riquadro",
        description:
          "Su un riquadro di errore, avviso o di un altro tipo che non fosse «info», ⌘⇧C ne creava uno nuovo dentro invece di toglierlo. Ora lo toglie, qualunque sia il tipo.",
      },
    ],
  },
  {
    version: "0.2.60",
    date: "2026-11-09",
    highlights: [
      {
        tag: "improved",
        title: "Un'icona più chiara per l'anteprima Markdown",
        description:
          "Il pulsante in alto che apre l'anteprima di un file Markdown mostra ora il simbolo di Markdown («M↓») al posto del libro aperto, e lo stesso simbolo accompagna il comando nella palette.",
      },
    ],
  },
  {
    version: "0.2.59",
    date: "2026-11-09",
    highlights: [
      {
        tag: "improved",
        title: "Digitazione più fluida",
        description:
          "A ogni tasto la barra di stato aggiorna solo i conteggi e la posizione del cursore, invece di ridisegnarsi tutta, e la posizione del cursore non fa più ricalcolare il resto della finestra. Nei documenti lunghi ogni tasto arriva sullo schermo prima.",
      },
    ],
  },
  {
    version: "0.2.58",
    date: "2026-11-09",
    highlights: [
      {
        tag: "fixed",
        title: "La barra della selezione mostra subito gli stili applicati",
        description:
          "Premendo grassetto, corsivo, sottolineato e gli altri pulsanti della barra che compare sul testo selezionato, il pulsante si colora subito, senza dover cliccare fuori dalla finestra. E selezionando testo già formattato, la barra colora i pulsanti degli stili che ha.",
      },
      {
        tag: "new",
        title: "Rimuovi formattazione",
        description:
          "Un nuovo pulsante nella barra della selezione toglie in un colpo tutti gli stili dal testo selezionato (grassetto, corsivo, sottolineato, evidenziato, codice e così via), senza spegnerli uno per uno. I link restano.",
      },
      {
        tag: "improved",
        title: "Lettera si apre più in fretta",
        description:
          "All'avvio la finestra carica un quarto di codice in meno: l'evidenziazione del codice, il riconoscimento della lingua, le note di rilascio, i pannelli della barra laterale e le animazioni arrivano quando servono, non prima.",
      },
      {
        tag: "improved",
        title: "Scrivere nei documenti lunghi è più leggero",
        description:
          "Nei documenti lunghi ogni tasto costa meno: il conteggio di parole e caratteri, la riga e la colonna nella barra di stato, l'evidenziazione dei blocchi di codice e l'aspetto delle tabelle rifanno i conti solo sul paragrafo che stai scrivendo, non su tutto il testo.",
      },
      {
        tag: "improved",
        title: "Un'app più snella",
        description:
          "Lettera usa per i download (aggiornamenti, suoni ambientali, immagini da un indirizzo) lo stesso client di rete del resto dell'app, invece di portarne con sé un secondo. Gli aggiornamenti seguono anche il proxy impostato nel sistema.",
      },
    ],
  },
  {
    version: "0.2.56",
    date: "2026-11-01",
    highlights: [
      {
        tag: "fixed",
        title: "L'anteprima Markdown si apre anche su un documento non salvato",
        description:
          "Il pulsante e ⌘⌥P funzionano su un documento mai salvato, senza chiedere dove salvarlo: l'anteprima mostra il testo com'è nell'editor. Il sorgente di un documento così si salva come file .md con ⌘S.",
      },
      {
        tag: "fixed",
        title: "Chiudere l'anteprima non lascia il sorgente a metà",
        description:
          "Chiudendo la vista doppia, o la scheda dell'anteprima con × o ⌘W, il documento restava nel sorgente senza più l'anteprima, e non la si poteva riattivare. Ora torna formattato, come quando si esce dall'anteprima. Se il sorgente ha modifiche non ancora salvate nel file, resta sorgente, e l'anteprima si riattiva con ⌘⌥P.",
      },
      {
        tag: "fixed",
        title: "Chiudere la vista doppia non perde un documento nuovo",
        description:
          "Con due documenti mai salvati, uno per riquadro, chiudere la vista doppia ne teneva uno solo. Ora restano entrambi; solo la copia dello stesso documento si unisce, come prima.",
      },
      {
        tag: "fixed",
        title: "⌘S salva anche nella vista codice accanto a un testo formattato",
        description:
          "Con un riquadro nel sorgente e l'altro nel testo formattato, ⌘S poteva non salvare. Ora salva sempre il riquadro attivo, e nel sorgente funziona anche una scorciatoia di Salva personalizzata.",
      },
    ],
  },
  {
    version: "0.2.55",
    date: "2026-11-01",
    highlights: [
      {
        tag: "new",
        title: "Scambia i riquadri",
        description:
          "Nella vista doppia, Vista › Scambia riquadri (⌘⌥S) mette a sinistra quello che stava a destra e viceversa. Con l'Anteprima Markdown scegli così da che parte scrivere il sorgente e da che parte vederlo formattato; ogni riquadro tiene la sua larghezza.",
      },
      {
        tag: "fixed",
        title: "Un documento non salvato si aggiorna in tutti e due i riquadri",
        description:
          "Aprendo la vista doppia su un documento mai salvato, quello che scrivevi in un riquadro non compariva nell'altro, che restava fermo al testo di partenza. Ora i due riquadri mostrano lo stesso documento anche prima del primo salvataggio, e salvandolo diventano entrambi quel file.",
      },
    ],
  },
  {
    version: "0.2.52",
    date: "2026-10-31",
    highlights: [
      {
        tag: "new",
        title: "Anteprima Markdown",
        description:
          "Un documento Markdown si può scrivere come testo sorgente in un riquadro e vederlo formattato nell'altro mentre si scrive. Vai in Vista › Anteprima Markdown, o premi ⌘⌥P: si torna all'editor normale con lo stesso comando. Mentre scorri il sorgente l'anteprima ti segue; se preferisci muoverla da sola, spegni lo scorrimento sincronizzato con l'icona a catena in alto a destra.",
      },
    ],
  },
  {
    version: "0.2.50",
    date: "2026-10-26",
    highlights: [
      {
        tag: "fixed",
        title: "I capitoli nuovi entrano nel Compila",
        description:
          "Un capitolo scritto dopo il primo Compila compariva in fondo all'elenco, non spuntato, e non si spostava né con le frecce né trascinandolo. Ora arriva in fondo già scelto e lo metti dove vuoi. Anche capitoli e ordine scelti restano quelli alla riapertura del Compila, senza dover riaprire il progetto.",
      },
      {
        tag: "fixed",
        title: "Aprire un'altra cartella chiude il progetto",
        description:
          "Dopo un progetto, aprendo una cartella qualsiasi la barra laterale mostrava ancora il titolo del vecchio progetto e «Compila Progetto» compilava i suoi capitoli. Ora il progetto si chiude quando apri una cartella che non gli appartiene.",
      },
    ],
  },
  {
    version: "0.2.49",
    date: "2026-10-25",
    highlights: [
      {
        tag: "fixed",
        title: "Il PDF del Compila è quello dell'anteprima",
        description:
          "«Esporta PDF» nel Compila salva il PDF che vedi nell'anteprima, con i numeri di pagina, le immagini dei capitoli, le formule e i diagrammi disegnati, le variabili del progetto e i margini scelti. Prima apriva la finestra di stampa, che perdeva numeri di pagina, immagini e formule. Per crearlo serve Google Chrome, come per l'anteprima; senza, si apre la finestra di stampa, dove ora formule e immagini compaiono ma i numeri di pagina no. In cima alle pagine dell'anteprima non compaiono più data e ora, e il frontmatter dei capitoli non finisce più nel testo.",
      },
      {
        tag: "fixed",
        title: "Modificare formule e diagrammi non duplica più il testo",
        description:
          "Allungando o accorciando il codice di una formula o di un diagramma, una parte del testo vecchio restava nel documento e ricompariva alla riapertura. Ora il documento riceve esattamente quello che scrivi, Annulla rimette il codice anche nel campo, e Backspace all'inizio del campo non fonde più la formula con il paragrafo sopra. Il campo resta aperto mentre scrivi: cliccando una formula a blocco o un diagramma si chiudeva subito, e i tasti finivano nel testo.",
      },
      {
        tag: "fixed",
        title: "«Math Inline» inserisce una formula",
        description:
          "La voce Insert › Math Inline del menu non faceva niente. Ora inserisce una formula nel punto del cursore, con il testo selezionato come codice. Le formule e i diagrammi nuovi si aprono già pronti per scrivere.",
      },
      {
        tag: "improved",
        title: "Riquadri di tutti i tipi",
        description:
          "Dalla palette (scrivi «callout») scegli uno degli otto tipi di riquadro: nota, informazione, consiglio, riuscito, importante, avviso, cautela, errore. Sul riquadro in cui ti trovi ne cambia il tipo, altrove ne crea uno nuovo. Prima dall'app si creava solo il riquadro informazione, e gli altri colori arrivavano solo da un file già scritto.",
      },
      {
        tag: "fixed",
        title: "Focus sui dialoghi resta acceso mentre scrivi",
        description:
          "Al primo tasto le battute si spegnevano e restava sbiadito tutto il testo. Ora restano accese finché non spegni la modalità.",
      },
      {
        tag: "fixed",
        title: "L'obiettivo di parole conta ogni parola una volta",
        description:
          "La barra di stato contava due volte le parole già registrate della sessione, e l'obiettivo del giorno si riempiva troppo in fretta. Le parole del primo minuto, invece, non entravano nelle statistiche. Ora il conteggio è giusto in tutti e due i posti.",
      },
    ],
  },
  {
    version: "0.2.48",
    date: "2026-10-24",
    highlights: [
      {
        tag: "new",
        title: "I file di codice si aprono così come sono",
        description:
          "I file di testo semplice e di codice (.txt, .ini, .bat, .py, .rs, .cpp, .json, .html e molti altri) si aprono in una vista apposita, come in un editor di codice: carattere a spaziatura fissa, numeri di riga, sintassi colorata e una barra in basso con il linguaggio e la posizione del cursore; dalla palette, «:» e un numero portano a quella riga. Niente viene interpretato come formattazione, e il file si salva esattamente come l'hai scritto, con gli stessi a capo e la stessa codifica, anche per i file creati su Windows. I .txt che fanno parte di un progetto restano capitoli di testo normali.",
      },
      {
        tag: "new",
        title: "Lettera c'è anche per i Mac con processore Intel",
        description:
          "Serve macOS 13.3 Ventura o successivo. Si scarica dalla pagina di download e si aggiorna da sola, come la versione per i Mac con chip Apple.",
      },
      {
        tag: "fixed",
        title: "Su macOS Lettera non risulta più «danneggiata»",
        description:
          "Scaricata dal browser, Lettera veniva bloccata da macOS come «danneggiata», e l'unico modo per aprirla era un comando nel Terminale. Ora l'app è firmata per intero: macOS chiede ancora una conferma, una volta sola, da Impostazioni di Sistema › Privacy e sicurezza › «Apri comunque».",
      },
      {
        tag: "fixed",
        title: "Su un macOS troppo vecchio l'avviso arriva prima di aprire Lettera",
        description:
          "Lettera richiede macOS 13.3 Ventura o successivo, perché l'editor usa funzioni che le versioni precedenti di macOS non hanno. Sui sistemi più vecchi ora non parte, e macOS avvisa che serve un sistema più recente.",
      },
      {
        tag: "fixed",
        title: "Salvare un file di codice non lo trasforma più in Markdown",
        description:
          "Aprire e salvare con Lettera un file .ini, .json, .py o .html lo riscriveva in Markdown, rovinandolo: un # diventava un titolo, gli asterischi corsivo, i rientri sparivano. Ora questi file non passano più dalla conversione.",
      },
      {
        tag: "fixed",
        title: "I file in sola lettura restano intatti",
        description:
          "Su macOS e Linux, salvare un file in sola lettura lo sovrascriveva senza avviso, e lo rendeva anche modificabile; su Windows il salvataggio falliva in silenzio. Ora Lettera lascia il file com'è e te lo dice, anche per i file bloccati dal Finder: per tenere le modifiche usa Salva con nome. Quando un documento non si salva per un altro motivo compare un avviso con il suo nome, mentre prima l'errore restava nascosto; e un salvataggio che fallisce a metà, per esempio a disco pieno, non lascia più file .tmp accanto al documento.",
      },
      {
        tag: "fixed",
        title: "Chiudere la finestra non fa più perdere le modifiche",
        description:
          "Con un'immagine o la Card Mode in primo piano, chiudendo la finestra di Lettera non compariva la domanda se salvare i documenti modificati, e le modifiche andavano perse. Ora la domanda compare sempre e ha anche «Annulla», che tiene la finestra aperta senza salvare né scartare; su Windows e Linux nemmeno Esc o la X del dialogo scartano più le modifiche. Se dopo «Salva e chiudi» resta qualcosa da salvare a mano, come un documento in sola lettura, un foglio senza titolo o un documento in Card Mode, la finestra resta aperta e un avviso dice cosa.",
      },
      {
        tag: "fixed",
        title: "I file .rtf si aprono come documenti formattati",
        description:
          "Un file .rtf veniva aperto come testo grezzo, pieno di codici di controllo. Ora viene importato come i .docx e gli .odt, con la sua formattazione.",
      },
      {
        tag: "fixed",
        title: "La ricerca nei file mostra solo i tuoi documenti",
        description:
          "La ricerca nella barra laterale trovava anche le copie della cronologia delle versioni: lo stesso testo compariva più volte, e un clic apriva una versione vecchia come se fosse il documento. Ora le versioni restano fuori, e la ricerca non segue più i collegamenti a file che stanno fuori dalla cartella.",
      },
      {
        tag: "improved",
        title: "Tutti i file Markdown trattati allo stesso modo",
        description:
          "I .mdown e i .mkd ora si aprono come documenti Markdown, anche con un doppio clic dal Finder o da Esplora file. La ricerca nei file, le anteprime nella barra laterale e i progetti riconoscono tutte le estensioni del Markdown (.md, .markdown, .mdx, .mdown, .mkd) e i testi .txt e .text, e i .mdx si sincronizzano come gli altri.",
      },
      {
        tag: "fixed",
        title: "Le azioni sulle tabelle non rovinano più le celle",
        description:
          "Svuotare una riga o una colonna, cancellare più celle, incollare su un'area o duplicare una riga scrivevano nel posto sbagliato dalla seconda cella in poi, e parte del testo andava persa. Ora ogni cella riceve il suo valore, l'operazione si annulla in un solo passo, e svuotare celle già vuote non lascia più un passo di annullamento che non fa niente.",
      },
      {
        tag: "fixed",
        title: "Aggiornare non fa più perdere le modifiche",
        description:
          "«Controlla aggiornamenti», dal menu e da Impostazioni › Info, installava la versione nuova e riavviava subito, senza salvare. Ora controlla soltanto: se c'è una versione nuova compare il banner in basso, e da lì l'aggiornamento chiede conferma e salva i documenti aperti prima di riavviare; mentre scarica e installa, l'editor resta in sola lettura. Con fogli senza titolo non salvati aspetta che tu li salvi; lo stesso fa con i documenti in Card Mode non salvati e con quelli che non riesce a salvare, per esempio perché in sola lettura, indicandoli per nome.",
      },
      {
        tag: "fixed",
        title: "Ripristinare una versione non rovina più il frontmatter",
        description:
          "Dal pannello Versioni, le righe del frontmatter finivano nel testo come un titolo e al salvataggio successivo comparivano due volte. Ora il frontmatter torna al suo posto, le immagini si vedono e il testo ripristinato non conta come parole scritte nella sessione.",
      },
      {
        tag: "fixed",
        title: "La famiglia del carattere cambia davvero il testo",
        description:
          "Qualunque carattere scegliessi nelle Impostazioni, il testo dell'editor restava in Literata, anche se l'anteprima mostrava quello giusto. Ora il carattere scelto arriva al testo.",
      },
      {
        tag: "fixed",
        title: "Lo zoom non raddoppia più",
        description:
          "Lo zoom dell'editor si applicava due volte: al 150% il testo diventava più del doppio, al 75% poco più della metà. Ora il valore scelto è quello che vedi, e la colonna cresce insieme al testo, così ogni riga tiene gli stessi caratteri.",
      },
      {
        tag: "fixed",
        title: "Codice e anteprima affiancati nei diagrammi",
        description:
          "L'opzione «Diagrammi: mostra codice e anteprima» restava sempre spenta. Ora i diagrammi Mermaid mostrano il codice accanto al disegno; per quelli già aperti quando la attivi, riapri il documento.",
      },
      {
        tag: "fixed",
        title: "Vai alla riga porta alla riga",
        description:
          "Scrivendo «:» e un numero nella palette e premendo Invio non succedeva niente, e quando il comando partiva il cursore finiva sempre sull'ultimo paragrafo. Ora porta alla riga indicata, contata come nel numero di riga della barra di stato, che a sua volta non conta più come a capo le variabili e le immagini in linea.",
      },
      {
        tag: "fixed",
        title: "Le notifiche del Pomodoro arrivano",
        description:
          "A fine sessione e a fine pausa non compariva nessuna notifica di sistema. Ora arriva, nella lingua dell'interfaccia.",
      },
      {
        tag: "fixed",
        title: "L'anteprima del Compila si carica",
        description:
          "Nel dialogo Compila l'anteprima del PDF restava vuota per un indirizzo sbagliato. Ora si carica. Per generarla serve Google Chrome installato sul computer.",
      },
      {
        tag: "fixed",
        title: "I link di Info e Novità si aprono",
        description:
          "I link in Impostazioni › Info e «Vedi tutte le release» nella finestra Novità non aprivano niente. Ora si aprono nel browser.",
      },
      {
        tag: "fixed",
        title: "Incolla senza formattazione e Duplica fanno quello che dicono",
        description:
          "Incollare senza formattazione un testo che conteneva tag HTML li trasformava in grassetto e titoli veri, e più righe finivano in un paragrafo solo. Ora il testo arriva così com'è, una riga per paragrafo. Duplica selezione ora conserva grassetto, corsivo e paragrafi.",
      },
      {
        tag: "fixed",
        title: "I riquadri con un titolo non perdono elenchi e codice",
        description:
          "In un riquadro con un titolo (> [!tip] Consiglio) il titolo si attaccava alla prima riga: un elenco perdeva la prima voce e un blocco di codice diventava codice in linea. Ora il titolo sta su una riga sua, in grassetto.",
      },
      {
        tag: "fixed",
        title: "Incollare un prezzo non crea una formula",
        description:
          "Dalla 0.2.47 un testo come «costa 5$ oggi e 10$ domani» resta testo quando apri un file. Ora resta testo anche quando lo incolli.",
      },
    ],
  },
  {
    version: "0.2.47",
    date: "2026-10-24",
    highlights: [
      {
        tag: "fixed",
        title: "Riquadri con più paragrafi, elenchi e codice",
        description:
          "Un riquadro (> [!note], > [!tip] e simili) che nel file Markdown conteneva più di un paragrafo si apriva spezzato: il primo paragrafo restava nel riquadro e il resto finiva in una citazione a parte, mentre elenchi e blocchi di codice diventavano testo semplice. Ora il riquadro tiene tutto il suo contenuto, anche quando lo salvi e lo riapri. I tipi tip, caution e important hanno anche il loro colore nell'editor, come già in stampa.",
      },
      {
        tag: "fixed",
        title: "Le attività annidate restano annidate",
        description:
          "Salvando un elenco di attività con sotto-attività, le sotto-attività venivano scritte allo stesso livello di quella principale, e alla riapertura l'annidamento era perso. Ora il rientro viene salvato. Nell'editor, inoltre, le attività hanno la stessa spaziatura degli altri elenchi, senza il vuoto che restava sotto un gruppo di sotto-attività.",
      },
      {
        tag: "fixed",
        title: "Niente più formule al posto dei prezzi",
        description:
          "Una riga come «costa 5$ oggi e 10$ domani» veniva letta come una formula, e il testo tra i due simboli del dollaro compariva in corsivo matematico. Ora una formula in linea comincia solo con un $ seguito subito da un carattere, come in Pandoc, e i prezzi restano testo.",
      },
      {
        tag: "fixed",
        title: "Tabelle, variabili e formule non si rovinano al salvataggio",
        description:
          "Una barra verticale scritta dentro una cella di tabella spezzava la riga al salvataggio, spostando le celle successive. Una variabile da sola in una cella o dentro un grassetto ({{titolo}} in **{{titolo}}**) spariva dal file. Le formule a blocco su più righe venivano salvate tutte su una riga. Ora tutti e tre arrivano su disco come li vedi.",
      },
      {
        tag: "fixed",
        title: "Formattazione annidata disegnata per intero",
        description:
          "Un corsivo dentro un evidenziato spezzava lo sfondo giallo in tre pezzi staccati; il codice in linea dentro un collegamento veniva spinto fuori dal link; nelle citazioni il codice usciva in corsivo e ogni voce di un elenco citato aveva le sue virgolette. I titoli di quinto e sesto livello si confondevano con il testo normale, e due paragrafi nella stessa voce di elenco sembravano un semplice a capo. Ora la resa è quella attesa.",
      },
      {
        tag: "fixed",
        title: "Etichette sulle frecce dei diagrammi",
        description:
          "Nei diagrammi Mermaid le etichette sulle frecce (per esempio «sì» e «no» in un diagramma di flusso) comparivano come riquadri vuoti. Ora il testo si vede, su uno sfondo che la freccia non attraversa.",
      },
    ],
  },
  {
    version: "0.2.46",
    date: "2026-10-19",
    highlights: [
      {
        tag: "fixed",
        title: "Installazione su Mac senza componenti aggiuntivi",
        description:
          "Il comando di installazione per Mac poteva far comparire la richiesta di installare gli strumenti da riga di comando per sviluppatori e, se la si rifiutava, si fermava senza installare nulla. Ora usa solo strumenti presenti su ogni Mac, non chiede la password agli account amministratore e apre Lettera appena installata.",
      },
      {
        tag: "improved",
        title: "Il focus sui dialoghi riconosce le convenzioni di ogni lingua",
        description:
          "La modalità Dialoghi ora riconosce le virgolette basse e alte tedesche („…“ e »…«), gli apici all'inglese anche quando la battuta contiene un apostrofo (‘I don’t know’, ‘Dov’è?’), la raya spagnola attaccata alle parole, il trattino medio usato al posto della lineetta e le battute che proseguono su più paragrafi. L'inciso del narratore tra due lineette, o dopo una virgola come in «rispose lei», resta fuori dal dialogo, e le lineette usate nella narrazione per un inciso non vengono più scambiate per battute. Una battuta con una parola in corsivo o in grassetto viene riconosciuta intera.",
      },
    ],
  },
  {
    version: "0.2.45",
    date: "2026-10-19",
    highlights: [
      {
        tag: "fixed",
        title: "Tempo di scrittura conteggiato davvero",
        description:
          "Chi scriveva di fila, senza pause, vedeva il tempo attivo della sessione restare quasi fermo e le parole al minuto a zero, perché ogni pausa tra un tasto e l'altro sotto il mezzo secondo veniva contata come zero. Ora il tempo si accumula anche durante la scrittura continua.",
      },
      {
        tag: "fixed",
        title: "Aprire un documento non conta più come parole scritte",
        description:
          "Passando a un documento più lungo di quello da cui era partita la sessione, la differenza finiva tra le parole scritte oggi, e andando avanti e indietro tra le schede il conteggio poteva crescere ancora. Ora contano solo le parole che scrivi o cancelli tu.",
      },
      {
        tag: "fixed",
        title: "Vista divisa: nessuna lettera persa tra i due pannelli",
        description:
          "Con lo stesso documento aperto nei due pannelli, le lettere scritte molto in fretta in uno potevano non arrivare mai all'altro, e scrivendo poi nell'altro pannello andavano perse. Lo stesso poteva succedere all'ultima lettera chiudendo la vista divisa subito dopo averla scritta. Ora i due pannelli si riallineano sempre.",
      },
      {
        tag: "improved",
        title: "Meno lavoro a ogni tasto",
        description:
          "Mentre scrivi, l'editor, la barra del titolo e le palette dei comandi non vengono più ridisegnati a ogni lettera, e parole, caratteri e posizione del cursore si calcolano una volta sola. Anche la conversione dell'intero documento, che prima avveniva a ogni tasto, ora si fa quando ti fermi un attimo (e comunque ogni due secondi al massimo); con lo stesso file aperto nei due pannelli della vista divisa l'altro pannello resta aggiornato in tempo reale. Indice del documento e frequenza delle parole si aggiornano anch'essi dopo una piccola pausa. Nei testi lunghi la differenza dovrebbe sentirsi.",
      },
    ],
  },
  {
    version: "0.2.44",
    date: "2026-10-18",
    highlights: [
      {
        tag: "fixed",
        title: "Scrittura fluida nei documenti con titoli",
        description:
          "Nei documenti con titoli ogni tasto faceva ridisegnare all'editor buona parte della pagina: le lettere comparivano in ritardo, il suono del tasto arrivava tardi e, nei testi lunghi, l'input si impuntava per secondi. Ora a ogni tasto si aggiorna solo il paragrafo in cui scrivi.",
      },
    ],
  },
  {
    version: "0.2.43",
    date: "2026-10-17",
    highlights: [
      {
        tag: "new",
        title: "Stampa",
        description:
          "Ora puoi mandare in stampa il documento da File › Stampa… o con ⌘P (Ctrl+P su Windows e Linux), anche dalla palette dei comandi. Si apre la finestra di stampa del sistema, da cui puoi scegliere la stampante o salvare un PDF. Il foglio riporta il documento com'è nell'editor, con formule e diagrammi disegnati e immagini, mentre righe lunghe, indirizzi e tabelle larghe vanno a capo dentro i margini. La pagina usa margini, dimensione del testo e interlinea scelti nelle Impostazioni di esportazione.",
      },
      {
        tag: "fixed",
        title: "Esportazione in PDF su macOS",
        description:
          "«Esporta come PDF» dalla palette dei comandi e l'esportazione PDF della compilazione del manoscritto non facevano nulla su macOS. Ora aprono la finestra di stampa del sistema, da cui salvi il PDF con il pulsante PDF.",
      },
      {
        tag: "fixed",
        title: "Gli elenchi numerati tengono il loro primo numero",
        description:
          "Un elenco numerato che in un file Markdown partiva da un numero diverso da 1 (per esempio 7.) si apriva ricominciando da 1, e al salvataggio il file veniva riscritto così. Ora la numerazione resta quella del file, anche in stampa.",
      },
      {
        tag: "fixed",
        title: "Un file aggiornato da un'altra app non viene più riscritto",
        description:
          "Quando un documento aperto e senza modifiche veniva cambiato da un altro programma, Lettera lo ricaricava ma lo considerava modificato, e poco dopo il salvataggio automatico lo riscriveva su disco cambiando la formattazione del Markdown (per esempio i trattini degli elenchi o la numerazione). Ora il file ricaricato resta com'è finché non lo modifichi tu.",
      },
    ],
  },
  {
    version: "0.2.42",
    date: "2026-10-04",
    highlights: [
      {
        tag: "improved",
        title: "Cherry MX: un suono vero per ogni tasto",
        description:
          "Il suono Cherry MX ora usa una registrazione diversa per ognuno degli 84 tasti, come il Cherry MX Brown, invece di sei campioni a rotazione. Ogni campione è il colpo del tasto con la sua coda naturale: le registrazioni originali contenevano anche il click di ritorno, troncato alla fine del file, che faceva sembrare il suono tagliato.",
      },
      {
        tag: "fixed",
        title: "I suoni dei tasti non spariscono più dopo l'anteprima nelle Impostazioni",
        description:
          "Ascoltare un suono nelle Impostazioni poteva lasciare l'editor in silenzio: su macOS può suonare una sola finestra alla volta, e l'anteprima si prendeva l'audio. Ora anche l'anteprima viene suonata dalla finestra dell'editor, e si sentono sia l'una sia i tasti.",
      },
      {
        tag: "improved",
        title: "Anteprima dei suoni immediata",
        description:
          "Quando apri la sezione Suoni delle Impostazioni, Lettera prepara in anticipo tutti i suoni dei tasti: cliccandoli, l'anteprima parte subito, anche passando da uno all'altro.",
      },
      {
        tag: "improved",
        title: "Un tocco più naturale nei suoni dei tasti",
        description:
          "Prima ogni colpo cambiava intonazione, fino al 10% sui tasti ripetuti, e il suono risultava modulato in modo meccanico. Ora l'intonazione resta quasi ferma e a variare è la forza del colpo: un colpo più deciso è più forte e più brillante, uno leggero più morbido. Quando scrivi veloce i tasti suonano un po' più leggeri, dopo una pausa più decisi, e Spazio e Invio un po' più fermi.",
      },
      {
        tag: "fixed",
        title: "I suoni seguono le cuffie e gli altoparlanti che usi",
        description:
          "Se cambiava l'uscita audio, per esempio staccando le cuffie o un'interfaccia audio, i suoni dei tasti e quelli ambientali continuavano a suonare sul dispositivo di prima e non si sentivano più. Ora passano da soli a quello nuovo.",
      },
    ],
  },
  {
    version: "0.2.41",
    date: "2026-10-04",
    highlights: [
      {
        tag: "fixed",
        title: "Suoni dei tasti e suoni ambientali di nuovo udibili con le interfacce audio",
        description:
          "Con un'interfaccia audio impostata su una frequenza molto alta, per esempio 192 kHz, i suoni dei tasti e i suoni ambientali risultavano attivi ma non si sentivano. Ora Lettera li riproduce a 48 kHz e il sistema li adatta al dispositivo, qualunque sia la sua frequenza.",
      },
    ],
  },
  {
    version: "0.2.40",
    date: "2026-10-04",
    highlights: [
      {
        tag: "fixed",
        title: "Thesaurus: niente sinonimi di verbi sotto i sostantivi",
        description:
          "Per alcune parole il Thesaurus mescolava ai sinonimi del sostantivo quelli di un verbo dalla stessa forma: per «suoni» proponeva anche «batto» e «strimpello», che vengono da «io suono». Ora ogni significato resta al suo posto, e diverse voci guadagnano sinonimi che prima andavano persi.",
      },
    ],
  },
  {
    version: "0.2.39",
    date: "2026-10-04",
    highlights: [
      {
        tag: "new",
        title: "Thesaurus: i sinonimi della parola che stai scrivendo",
        description:
          "Metti il cursore su una parola, o selezionala, e premi Cmd+Maiusc+T (Ctrl+Maiusc+T su Windows e Linux): accanto alla parola compaiono i sinonimi, divisi per significato. Scegli con le frecce e Invio, e la parola viene sostituita mantenendo maiuscole, grassetto, corsivo e link; Cmd+Z la riporta com'era. Lo trovi anche nella palette dei comandi, nel menu Modifica e nella barra di formattazione. Funziona in italiano e in inglese, segue la lingua del documento e si può cambiare dal riquadro.",
      },
      {
        tag: "new",
        title: "Sinonimi già nella forma giusta",
        description:
          "Se cerchi «cantavamo» trovi «canticchiavamo» e «facevamo la spia», per «case» trovi «abitazioni»: il sinonimo prende il tempo, la persona, il genere e il numero della parola che sostituisce. Quando non si può ricavare la forma, il sinonimo resta in forma base ed è segnato come tale, così sai che va adattato. Se preferisci le forme base, l'opzione «Adatta la forma del sinonimo» è nelle Impostazioni, sotto Editor.",
      },
      {
        tag: "new",
        title: "Tutto sul tuo computer",
        description:
          "I dizionari dei sinonimi sono dentro l'app e si caricano solo la prima volta che apri il Thesaurus: nessuna parola del tuo testo viene inviata in rete. Sinonimi italiani dal Wikizionario, forme da Morph-it!, inglese da Open English WordNet; le licenze sono in Impostazioni → Info.",
      },
      {
        tag: "improved",
        title: "La palette dei comandi mette prima ciò che hai scritto",
        description:
          "Nella palette (Cmd+K) i comandi che contengono le lettere che hai digitato, nell'ordine in cui le hai digitate, compaiono prima di quelli che le hanno solo sparse qua e là: scrivendo «sinon» il primo risultato è «Sinonimi».",
      },
      {
        tag: "fixed",
        title: "Le scorciatoie dei menu funzionano di nuovo da tastiera",
        description:
          "Su macOS alcune scorciatoie mostrate nei menu, come Cmd+Opzione+T per la macchina da scrivere o Cmd+Opzione+F per la modalità focus, non facevano nulla se premute: funzionavano solo scegliendo la voce dal menu. Ora rispondono anche dalla tastiera.",
      },
    ],
  },
  {
    version: "0.2.38",
    date: "2026-10-03",
    highlights: [
      {
        tag: "fixed",
        title: "Pulsanti della finestra allineati alla barra",
        description:
          "Su macOS i pulsanti rosso, giallo e verde stavano qualche punto più in alto delle icone e delle schede accanto. Ora sono centrati nella barra del titolo, come nella finestra delle Impostazioni.",
      },
    ],
  },
  {
    version: "0.2.37",
    date: "2026-10-03",
    highlights: [
      {
        tag: "new",
        title: "Un mixer per i suoni ambientali",
        description:
          "Componi la tua atmosfera sovrapponendo più suoni: pioggia, temporale, caminetto, ruscello, onde, caffè e rumore. Ognuno ha il suo volume, c'è un volume generale e un tasto per mettere tutto in pausa senza perdere il mix. Lo apri da «Suoni» nella barra di stato, mentre scrivi, oppure dalle Impostazioni. Il comando «Suoni ambientali: Play/Pausa» funziona anche in modalità senza distrazioni.",
      },
      {
        tag: "new",
        title: "Mix con nome",
        description:
          "Salva le atmosfere che ti piacciono, per esempio «Sera di pioggia», e richiamale con un clic dal menu Mix. Nelle Impostazioni puoi rinominarle o eliminarle, con la possibilità di annullare.",
      },
      {
        tag: "new",
        title: "Suoni registrati dal vero",
        description:
          "I suoni ambientali ora sono registrazioni reali, ciascuna in due varianti: pioggia in campagna o in cortile, caminetto nella stanza o il suo crepitio, e così via. Si scaricano la prima volta che li accendi, da uno a tre megabyte l'uno, e poi funzionano anche senza connessione. Partono, si fermano e cambiano variante con una dissolvenza. Chi ascoltava la pioggia o il bosco li ritrova nel mixer.",
      },
      {
        tag: "improved",
        title: "Rumore bianco, rosa e marrone allo stesso volume degli altri suoni",
        description:
          "Accanto al rumore bianco ci sono il rosa e il marrone, più morbidi e profondi. Il rumore bianco, che era molto più forte degli altri suoni, ora suona più basso: se ti serve, alza il suo volume nel mixer.",
      },
      {
        tag: "fixed",
        title: "Il pannello del Pomodoro si vede di nuovo",
        description:
          "Premendo Pomodoro nella barra di stato il pannello restava nascosto dietro la barra e se ne vedeva solo l'ombra. Ora si apre per intero sopra il pulsante.",
      },
    ],
  },
  {
    version: "0.2.34",
    date: "2026-10-01",
    highlights: [
      {
        tag: "fixed",
        title: "Il cursore da tastiera si vede in ogni tema",
        description:
          "Spostandoti con Tab, il contorno che indica dove sei era quasi trasparente e su molti temi non si distingueva dallo sfondo. Ora è pieno e ben visibile, e compare anche con il contrasto forzato di Windows attivo.",
      },
      {
        tag: "improved",
        title: "Colori d'accento più leggibili",
        description:
          "Il colore d'accento ha ora una tonalità per i temi chiari e una per quelli scuri, scelte perché il testo colorato, come il file attivo nella barra laterale, resti leggibile. Le tonalità cambiano un po': l'arancione, per esempio, è più scuro sui temi chiari. I temi ad alto contrasto tengono la loro palette e non usano più l'accento.",
      },
      {
        tag: "improved",
        title: "Schede e menu si usano anche da tastiera",
        description:
          "Le schede in alto si scorrono con le frecce, si aprono con Invio, si rinominano con F2, si chiudono con Canc e si spostano con Alt più freccia. I menu del tasto destro si aprono, si scorrono con le frecce e si chiudono con Esc. Nei file c'è la nuova voce «Sposta in…», alternativa al trascinamento, e la barra laterale si allarga con le frecce quando la maniglia ha il focus.",
      },
      {
        tag: "improved",
        title: "Testi più leggibili nella barra laterale",
        description:
          "Le scritte secondarie, come le schede inattive, i titoli di sezione e le statistiche, erano troppo chiare su sfondo chiaro. Ora hanno un contrasto adeguato in tutti i temi, compreso Seppia. La barra dell'obiettivo giornaliero, che quasi non si vedeva, ha un colore proprio.",
      },
      {
        tag: "fixed",
        title: "Barra laterale chiusa e modalità senza distrazioni",
        description:
          "Con la barra laterale chiusa, Tab entrava comunque nei suoi pulsanti invisibili. Ora li salta. Nella modalità senza distrazioni, spostandoti con Tab compaiono la barra del titolo, la barra laterale e quella di stato che prima restavano nascoste.",
      },
      {
        tag: "fixed",
        title: "Errori sui file spiegati",
        description:
          "Se rinominare, creare, duplicare o spostare un file non riesce, ora compare un messaggio con il motivo e il campo resta aperto per correggere il nome. Prima non succedeva niente. In finestre strette, inoltre, la barra laterale lascia più spazio al documento.",
      },
      {
        tag: "improved",
        title: "Barra di formattazione, palette e ricerca da tastiera",
        description:
          "I pulsanti della barra che compare sul testo selezionato ora rispondono a Invio e Spazio e si raggiungono con Alt più F10, con le frecce per spostarsi. La palette dei comandi e la ricerca restituiscono il cursore al testo quando le chiudi. Mod più Maiusc più K apre il campo del collegamento, Mod più Invio apre il collegamento sotto il cursore, Mod più Alt più freccia su o giù sposta il blocco. Per la dimensione della tabella nella palette ci sono ora due campi numerici.",
      },
      {
        tag: "improved",
        title: "Codice, evidenziato e barra di stato più leggibili",
        description:
          "I colori del codice sono ora scelti per ogni tema perché i commenti, le stringhe e le parole chiave si leggano bene, e il testo evidenziato non è più nero su sfondo scuro. La barra di stato non usa più scritte sbiadite, i pulsanti di zoom sono più grandi e il timer Pomodoro si chiude con Esc ed è tradotto.",
      },
      {
        tag: "improved",
        title: "Immagini e pannelli divisi con la tastiera",
        description:
          "La larghezza dell'immagine selezionata si cambia con le frecce, il ritaglio si fa con le frecce e Invio, e le proporzioni dei due pannelli affiancati si regolano con le frecce quando il divisore ha il focus. Anche le schede dei pannelli e i loro menu funzionano come quelle in alto.",
      },
      {
        tag: "improved",
        title: "Card: opzioni evidenti e usabili senza mouse",
        description:
          "Nelle impostazioni delle card e nel pannello di esportazione la voce scelta ora si distingue davvero, con il colore principale, e ogni interruttore, campo e selettore di colore ha un nome. Le card si riordinano con Spazio sulla maniglia e le frecce, con gli annunci in italiano, e il pannello Panoramica nomina ogni miniatura con le sue prime parole. I comandi sopra le card si leggono anche nei temi chiari e se l'esportazione o il salvataggio falliscono compare un messaggio.",
      },
      {
        tag: "improved",
        title: "Schermata iniziale e benvenuto più accessibili",
        description:
          "Il titolo animato della schermata iniziale si ferma dopo cinque secondi e non parte affatto se hai chiesto meno movimento nel sistema. La ricerca nei file recenti ha un nome e annuncia i risultati. Nel benvenuto le scelte a segmenti si cambiano con le frecce, i puntini dei passi sono più grandi e ogni passo viene annunciato.",
      },
      {
        tag: "improved",
        title: "Impostazioni leggibili e usabili da tastiera",
        description:
          "Le sezioni delle impostazioni si scorrono con le frecce, e ogni interruttore, selettore e cursore ha ora un nome letto dagli screen reader. Le scelte attive (tema, colore d'accento, suoni, sfondo senza distrazioni) si vedono dal colore principale e non solo da una sfumatura. Le scritte di descrizione, prima troppo chiare, hanno un contrasto adeguato in ogni tema, e gli interruttori spenti si distinguono dal fondo. Il menu a tendina dei selettori si usa con le frecce, la digitazione ed Esc. Registrando una scorciatoia puoi confermare con Invio e raggiungere OK e Annulla con Tab.",
      },
      {
        tag: "improved",
        title: "Compilazione dei progetti accessibile",
        description:
          "La finestra Compila si chiude con Esc, tiene il cursore al suo interno e lo restituisce a chi l'ha aperta. I documenti si riordinano anche con i pulsanti Sposta su e Sposta giù, oltre al trascinamento, e il menu dei formati di esportazione si usa da tastiera. I campi hanno un'etichetta e l'anteprima si legge anche nei temi scuri.",
      },
      {
        tag: "improved",
        title: "Campi e messaggi di errore più visibili in ogni tema",
        description:
          "I campi di testo hanno ora un bordo ben visibile, prima quasi invisibile, e il rosso dei messaggi di errore e dei pulsanti di eliminazione è stato ritarato per i temi Carta, Nord, Dracula e Solarized Scuro, dove era troppo chiaro o troppo spento. Anche il testo secondario di Seppia, Carta, Nord, Dracula e Solarized Scuro è più leggibile, in particolare quando passi il mouse su una riga. Le scritte più piccole (10 px) sono state portate a 11 px.",
      },
      {
        tag: "fixed",
        title: "Schermata di errore in italiano",
        description:
          "Se qualcosa si rompe durante la visualizzazione, la schermata con il pulsante per copiare il rapporto ora parla la lingua dell'app ed è annunciata dagli screen reader. L'immagine aperta come file ha il nome del file come descrizione.",
      },
      {
        tag: "fixed",
        title: "Tema e pianificazione della modalità scura",
        description:
          "Con la pianificazione attiva non riuscivi a scegliere Chiaro, Carta o Seppia: il tema tornava sempre quello pianificato. Ora il tema scelto vale fuori dalle ore scure, e dentro quelle ore si usa la sua versione scura (Nord, Dracula e simili restano come sono, i temi ad alto contrasto passano alla loro versione scura). Il colore d'accento seguiva la tonalità sbagliata quando la pianificazione cambiava tema. Con un tema ad alto contrasto i colori d'accento sono ora disabilitati, con la spiegazione: quei temi hanno una tavolozza fissa.",
      },
      {
        tag: "improved",
        title: "Statistiche, notifiche e campi numerici più accessibili",
        description:
          "I grafici della settimana e dei 30 giorni hanno una tabella con gli stessi numeri per chi usa uno screen reader, e la barra dell'obiettivo giornaliero non cambia più colore a seconda del sistema ma indica «Raggiunto» a parole. Le notifiche con un'azione, come Annulla dopo uno spostamento, restano visibili 20 secondi. I campi numerici di Pomodoro e dell'obiettivo si possono svuotare e riscrivere mentre digiti. La finestra delle impostazioni si sposta anche con le frecce, dalla maniglia in alto a sinistra, e i pulsanti di formattazione e della schermata iniziale dichiarano la loro scorciatoia agli screen reader.",
      },
      {
        tag: "fixed",
        title: "I colori di stato seguono il tema scelto",
        description:
          "Il verde, l'arancione e il rosso della barra di stato, dell'indicatore di sincronizzazione e della cronologia delle versioni sceglievano la tonalità in base al tema del sistema operativo e non a quello dell'app: con un tema chiaro su un sistema scuro il testo colorato diventava poco leggibile. Ora seguono il tema che hai scelto.",
      },
      {
        tag: "improved",
        title: "Finestre e pulsanti più coerenti",
        description:
          "La finestra dei modelli, quella delle scorciatoie, l'inserimento di immagini e le Novità si comportano ora allo stesso modo: il cursore resta dentro la finestra, Esc la chiude (durante la registrazione di una scorciatoia annulla solo la registrazione) e a chiusura il cursore torna dov'era. I pulsanti di testo e di icona hanno stile, altezza minima e stati uguali in tutta l'app, e gli stati verde, arancione e rosso usano colori verificati in ogni tema.",
      },
      {
        tag: "improved",
        title: "L'aggiornamento dice a che punto è",
        description:
          "Dopo Aggiorna e riavvia l'avviso restava fermo su tre puntini finché non finiva tutto. Ora mostra quanto è stato scaricato, con una barra che si riempie, e poi quando installa e riavvia. Se qualcosa va storto lo scrive e offre Riprova, invece di tornare al pulsante come se niente fosse. Lo stesso vale per Controlla aggiornamenti, e i messaggi sono tradotti.",
      },
      {
        tag: "improved",
        title: "Lettori di schermo",
        description:
          "La lingua della pagina segue quella dell'interfaccia, le schede annunciano le modifiche non salvate, i risultati della ricerca e l'importazione vengono letti, e l'indicatore di sincronizzazione dice il suo stato a parole.",
      },
      {
        tag: "fixed",
        title: "«All'avvio: foglio bianco» apre davvero un foglio bianco",
        description:
          "Scegliendo in Impostazioni › Generali di partire da un foglio bianco, Lettera mostrava comunque la schermata iniziale. Ora si apre un documento nuovo, pronto per scrivere.",
      },
      {
        tag: "fixed",
        title: "La lingua dell'interfaccia resta quella scelta",
        description:
          "Chi usava Lettera in inglese se la ritrovava in italiano a ogni avvio. Ora la lingua scelta nelle impostazioni resta quella anche dopo la riapertura.",
      },
    ],
  },
  {
    version: "0.2.33",
    date: "2026-09-29",
    highlights: [
      {
        tag: "fixed",
        title: "L'esportazione in Word funziona di nuovo",
        description:
          "Nella 0.2.32 l'esportazione in DOCX si fermava con un errore e non scriveva nessun file. Ora il documento Word viene creato, sia dal singolo documento sia dalla compilazione dei progetti.",
      },
      {
        tag: "fixed",
        title: "Esporti dove vuoi",
        description:
          "Salvare un export in una cartella mai aperta in Lettera, come Scrivania o Download, veniva rifiutato. Ora il file scelto nel dialogo di salvataggio si scrive ovunque: vale per Markdown, HTML, Word, OpenDocument, per le card e per le impostazioni esportate.",
      },
      {
        tag: "fixed",
        title: "File › Esporta mostra i formati",
        description:
          "Con l'interfaccia in italiano la voce di menu apriva la palette dei comandi vuota. Ora la apre già filtrata sui comandi di esportazione.",
      },
    ],
  },
  {
    version: "0.2.32",
    date: "2026-09-29",
    highlights: [
      {
        tag: "new",
        title: "Esporta in OpenDocument (.odt)",
        description:
          "Accanto a Word c'è ora il formato aperto di LibreOffice e degli altri editor che seguono lo standard ISO. Lo trovi nella palette dei comandi, come «Esporta come OpenDocument (ODT)», e fra i formati della compilazione dei progetti. Lo stile scelto in Impostazioni › Esporta vale per entrambi.",
      },
      {
        tag: "improved",
        title: "Il file Word arriva completo",
        description:
          "Le note diventano note a piè di pagina vere, i link si aprono con un clic, le immagini sono incorporate con le loro proporzioni e la didascalia. Ogni elenco numerato riparte da capo (o dal numero da cui parte in Lettera), il secondo paragrafo di una voce non prende un pallino in più, le liste dentro le citazioni restano e i blocchi di codice tengono le righe. Il documento ha la lingua di scrittura impostata, così la correzione ortografica di Word parte nella lingua giusta, e non porta più «Un-named» come autore.",
      },
      {
        tag: "fixed",
        title: "La compilazione in Word non scrive più asterischi e cancelletti",
        description:
          "Esportando un progetto in DOCX il Markdown finiva nel file così com'era, con **grassetti**, elenchi e note in chiaro. Ora ogni capitolo passa per lo stesso convertitore del documento singolo: note numerate di seguito da un capitolo all'altro, immagini, e il carattere, l'interlinea, i margini e i numeri di pagina scelti nelle impostazioni di compilazione.",
      },
      {
        tag: "fixed",
        title: "I richiami alle note non si perdono più salvando",
        description:
          "Aprendo un file Markdown con note, il richiamo [^1] veniva letto come un semplice numero in apice e al salvataggio diventava ^1^, staccato dalla sua nota. Ora resta un richiamo. I file già salvati in quel modo non si correggono da soli: nel file va rimesso [^1] al posto di ^1^.",
      },
    ],
  },
  {
    version: "0.2.31",
    date: "2026-09-29",
    highlights: [
      {
        tag: "fixed",
        title: "Niente più avviso di Markdown escapato sui file sani",
        description:
          "Riaprendo un documento salvato da Lettera con qualche parentesi quadra, come [sic] o [N.d.T.], compariva l'avviso «Markdown con caratteri escapati rilevato» anche se il testo si vedeva benissimo. Ora l'avviso resta per i file che ne hanno davvero bisogno, quelli in cui titoli, grassetti e tabelle si leggono come simboli. La copia pulita, poi, non sovrascrive più quella creata in precedenza.",
      },
    ],
  },
  {
    version: "0.2.30",
    date: "2026-09-29",
    highlights: [
      {
        tag: "new",
        title: "Lettera ha la sua icona",
        description:
          "Al posto del simbolo provvisorio c'è la L con il pennino, blu notte su carta avorio, nel Dock, nella barra delle applicazioni e nel menu delle app.",
      },
      {
        tag: "improved",
        title: "Il nome si scrive con la maiuscola",
        description:
          "L'app, i menu e i file da scaricare si chiamano Lettera e non più lettera. Chi l'ha già installata la aggiorna come ha sempre fatto.",
      },
      {
        tag: "fixed",
        title: "I link in Info portano a pagine che si aprono",
        description:
          "Repository GitHub e Documentazione puntavano al codice sorgente, che è privato, e aprivano una pagina di errore. Ora si chiamano Download e versioni e Guida all'installazione, e portano alla pagina pubblica delle release.",
      },
    ],
  },
  {
    version: "0.2.29",
    date: "2026-09-27",
    highlights: [
      {
        tag: "improved",
        title: "Impostazioni riordinate per quello che cerchi",
        description:
          "Le schede sono sempre dodici, ma raccolgono le voci per argomento. Generali riunisce cosa succede all'avvio (schermata principale o foglio bianco, riprendere da dove avevi lasciato) e come la barra laterale mostra i file. Modalità di scrittura tiene insieme concentrazione, macchina da scrivere e senza distrazioni, prima sparse fra Editor, Esperienza e una scheda a parte. Esperienza diventa Suoni; Statistiche e Pomodoro diventano Scrittura quotidiana. La finestra di benvenuto si riapre da Info, accanto a Novità e Documentazione.",
      },
      {
        tag: "fixed",
        title: "La scelta fra impostazioni globali e del vault si vede anche senza sincronizzazione",
        description:
          "L'opzione per tenere le impostazioni dentro il vault compariva soltanto a sincronizzazione attiva, anche se serve pure su un solo dispositivo per avere impostazioni diverse in vault diversi. Ora sta sotto la scelta del vault, in Vault e dati.",
      },
      {
        tag: "fixed",
        title: "Etichette tradotte e più chiare",
        description:
          "Le posizioni della macchina da scrivere erano scritte sempre in italiano, i suoni ambientali e la parola Volume sempre in inglese: ora seguono la lingua scelta. Fra le scelte dei suoni la voce per spegnerli si chiama Nessuno invece di Disabilita, e la dimensione del testo in Senza distrazioni si regola con − e + come quella dell'editor.",
      },
    ],
  },
  {
    version: "0.2.28",
    date: "2026-09-27",
    highlights: [
      {
        tag: "fixed",
        title: "Cmd+S non fa più scattare un falso avviso",
        description:
          "Dopo un salvataggio con Cmd+S (Ctrl+S su Windows e Linux), il salvataggio automatico successivo poteva chiedere se sovrascrivere un file «modificato fuori da Lettera», quando l'unica modifica era la tua. Ora la scorciatoia salva esattamente come File → Salva, e l'avviso compare solo quando il file è cambiato davvero da un'altra parte.",
      },
      {
        tag: "fixed",
        title: "La ricerca nel workspace arriva fino in fondo",
        description:
          "I file dentro cartelle annidate per più di tre livelli restavano fuori dai risultati della ricerca. Ora viene esplorata tutta la struttura, a qualsiasi profondità.",
      },
      {
        tag: "improved",
        title: "Sincronizzazione più leggera mentre scrivi",
        description:
          "Il lavoro della sincronizzazione non gira più sul thread dell'interfaccia, quindi un salvataggio non può far scattare l'editor mentre scrivi. Ogni documento cambiato viene salvato su disco una volta sola invece di due, e quando si collega un dispositivo i file del vault vengono letti e inviati alcuni alla volta invece che uno dopo l'altro, così il primo allineamento di un vault grande finisce prima.",
      },
    ],
  },
  {
    version: "0.2.27",
    date: "2026-09-26",
    highlights: [
      {
        tag: "improved",
        title: "La sincronizzazione del vault, rifatta dalle fondamenta",
        description:
          "Ogni documento sincronizzato porta ora dentro di sé il percorso del suo file nel vault, verificato anche dal motore di sincronizzazione prima di scrivere qualsiasi cosa su disco: due dispositivi chiamano lo stesso file allo stesso modo anche se lo creano quando non sono collegati. Rinomini e la rinomina segue il documento senza spezzarne la storia; sposti un file fuori dal vault e smette di viaggiare. Oltre ai .md, .markdown e .txt viaggiano anche .mdown, .mkd, .text, .org e .rmd. All'avvio, se un documento e il file su disco non coincidono, vince il file: è quello che hai visto per ultimo.",
      },
      {
        tag: "new",
        title: "Quando una modifica arriva mentre stai scrivendo",
        description:
          "Se il file non è aperto, viene scritto e basta. Se è aperto e non hai modifiche in sospeso, la scheda si ricarica da sola. Se invece stavi scrivendo, compare lo stesso avviso che Lettera mostra già per i file cambiati da fuori, con la scelta fra ricaricare e tenere la tua versione: nessuno decide al posto tuo. Una cancellazione fatta su un altro dispositivo sposta il file nel cestino di sistema invece di eliminarlo, e se il file non si riesce a scrivere il contenuto viene messo da parte in .lettera/pending dentro il vault, mai perso.",
      },
      {
        tag: "new",
        title: "La sincronizzazione si mette in pausa, e lo dice",
        description:
          "Senza un vault, o con un vault che in quel momento non è raggiungibile (un disco esterno staccato, una cartella di rete giù), i documenti non si muovono e l'indicatore nella barra del titolo lo segnala. È una scelta di prudenza: un vault che non c'è non deve essere scambiato per un vault vuoto, altrimenti una cancellazione partirebbe verso tutti i dispositivi.",
      },
      {
        tag: "new",
        title: "Le impostazioni scelgono dove abitare",
        description:
          "In Impostazioni, Vault e dati trovi un interruttore che vale per tutta la configurazione: impostazioni, scorciatoie, snippet e statistiche. Globali dell'app, e allora seguono Lettera e restano quando cambi vault; oppure legate al vault, e allora vivono in .lettera dentro di esso, così vault diversi possono avere impostazioni diverse. Cambiando scelta i file vengono copiati nella nuova sede, non azzerati, e i vecchi restano dov'erano. Con questo torna anche la sincronizzazione delle impostazioni fra dispositivi, che mancava da quando è stata ritirata la cartella cloud. Le statistiche di scrittura si sommano invece di sovrascriversi: se hai scritto su due dispositivi, il totale è la somma.",
      },
      {
        tag: "improved",
        title: "I backup coprono tutto il vault, e pesano molto meno",
        description:
          "Lo snapshot non fotografa più solo i file aperti: con un vault contiene il vault intero, perché il file che rimpiangerai è quasi sempre quello che non aprivi da un mese. I file aperti da fuori vengono comunque salvati, in una cartella ospiti/ che li tiene distinti. Ogni snapshot copia solo ciò che è cambiato dal precedente e per il resto usa collegamenti fisici: ripulire i vecchi snapshot resta sicuro, il contenuto sopravvive finché esiste un collegamento. Senza vault non cambia niente rispetto a prima. Se la cartella dei backup diventa illeggibile o piena, Lettera lo dice una volta e si ferma, invece di riprovare ogni cinque minuti in silenzio.",
      },
      {
        tag: "new",
        title: "Cronologia delle versioni, documento per documento",
        description:
          "Ogni documento del vault conserva i suoi stati precedenti in .lettera/history. Non a ogni battuta: quando il testo si assesta per un minuto o quando cambia di parecchio. La nuova scheda Versioni nella barra laterale li elenca, mostra quali righe ci sono in una versione e non nel testo di adesso, e permette di ripristinarne una. Prima di sostituire il testo attuale Lettera lo tiene come versione, quindi ripensarci non costa nulla. La cronologia resta su questo dispositivo e non viene sincronizzata: ognuno costruisce la propria mentre scrive. La puoi disattivare in Impostazioni, Vault e dati.",
      },
    ],
  },
  {
    version: "0.2.25",
    date: "2026-09-26",
    highlights: [
      {
        tag: "fixed",
        title: "Salvare a mano non cancella più il frontmatter",
        description:
          "Il blocco fra i due --- in cima a un file Markdown (titolo, tag, data, come nei file di Obsidian, Hugo o Jekyll) veniva conservato dal salvataggio automatico ma perso da tutti gli altri: Cmd+S, File → Salva, Salva con nome, «Salva e chiudi» all'uscita ed esportazione in Markdown dalla tavolozza dei comandi. Ora resta al suo posto in ogni caso. Anche i salvataggi manuali passano dal file temporaneo, come quello automatico.",
      },
      {
        tag: "fixed",
        title: "«Salva e chiudi» salva quello che hai scritto per ultimo",
        description:
          "Chiudendo Lettera con modifiche non salvate e scegliendo di salvarle, sul disco finiva il testo com'era all'ultimo salvataggio, non quello che avevi davanti: le ultime frasi andavano perse. Ora per la scheda visibile in ogni riquadro viene salvato il contenuto dell'editor.",
      },
      {
        tag: "new",
        title: "La sincronizzazione porta davvero i file del vault",
        description:
          "Fino a questa versione i dispositivi di uno space si collegavano e si cifravano a vicenda, ma i documenti che scrivevi non entravano mai nella sincronizzazione. Ora ogni file di testo del vault (.md, .markdown, .txt) viaggia tra i dispositivi: salvataggi, rinomine e spostamenti arrivano agli altri, un file modificato altrove si aggiorna sul disco e nella scheda aperta se non hai modifiche in sospeso, un file eliminato altrove finisce nel Cestino invece di sparire. All'avvio vince il disco: quello che hai scritto a sincronizzazione spenta non viene sovrascritto. Serve un vault scelto in Impostazioni → Vault e dati; immagini e allegati restano fuori.",
      },
      {
        tag: "fixed",
        title: "Modifiche contemporanee che si uniscono davvero",
        description:
          "Quando due dispositivi modificavano lo stesso documento in punti diversi, l'unione ne teneva uno solo e scartava l'altro, perché ogni salvataggio riscriveva il testo da capo. Ora viene registrato solo il tratto cambiato, così entrambe le modifiche sopravvivono e la cronologia della sincronizzazione non cresce di una copia intera del documento a ogni salvataggio.",
      },
      {
        tag: "fixed",
        title: "Le scorciatoie rimappate funzionano",
        description:
          "Grassetto, corsivo, sottolineato, codice e Titolo 1, 2 e 3 si potevano associare a una nuova combinazione in Impostazioni → Scorciatoie, ma la nuova combinazione non faceva nulla. Ora funziona, e su Mac funzionano anche le combinazioni con Opzione che scegli tu.",
      },
      {
        tag: "fixed",
        title: "Tipografia intelligente e chiusura delle parentesi rispondono all'interruttore",
        description:
          "I due interruttori in Impostazioni → Editor non cambiavano niente: virgolette curve, trattini e puntini di sospensione venivano sostituiti sempre, e la chiusura automatica delle parentesi non esisteva. Ora la tipografia intelligente si spegne davvero, anche in Modalità Card, e con la chiusura automatica attiva ( [ e { aggiungono la parentesi di chiusura quando dopo il cursore non c'è una parola, la parentesi di chiusura digitata la scavalca, Backspace in una coppia vuota la toglie tutta e un testo selezionato viene racchiuso.",
      },
      {
        tag: "fixed",
        title: "Modalità Card e Cerca e sostituisci in italiano",
        description:
          "Il pannello delle impostazioni delle card, l'esportazione, Cerca e sostituisci e i pulsanti di allineamento comparivano in inglese. Nell'elenco delle scorciatoie, nella tavolozza dei comandi e nella barra laterale della Modalità Card alcune voci mostravano il codice interno al posto del nome. In inglese, l'obiettivo di parole giornaliero compariva in italiano. Ora ogni etichetta è tradotta in entrambe le lingue.",
      },
    ],
  },
  {
    version: "0.2.24",
    date: "2026-09-26",
    highlights: [
      {
        tag: "fixed",
        title: "Rinominare una cartella non lascia indietro le schede aperte",
        description:
          "Se rinominavi o spostavi una cartella dalla barra laterale, le schede dei file che conteneva continuavano a puntare al vecchio percorso, che non esisteva più. Ora seguono la cartella, anche quando il file sta in una sottocartella, e il titolo della scheda prende il nuovo nome del file.",
      },
    ],
  },
  {
    version: "0.2.23",
    date: "2026-09-26",
    highlights: [
      {
        tag: "new",
        title: "Suoni di tastiera registrati da tastiere vere",
        description:
          "I suoni di digitazione sintetizzati (Typewriter, Mechanical, Click) lasciano il posto a registrazioni di tastiere meccaniche: Cherry MX, Cherry MX Brown e Topre, in Impostazioni → Esperienza. Il Cherry MX Brown ha un campione per ogni tasto, così lo spazio, l'invio e le lettere suonano ognuno a modo suo. Quando scegli un suono o sposti il volume lo senti subito, anche dalla finestra delle Impostazioni. I campioni vengono dai pacchetti di Mechvibes (licenza MIT), citati in Impostazioni → Info. Se usavi uno dei vecchi suoni passi in automatico a Cherry MX; se li avevi spenti restano spenti.",
      },
      {
        tag: "fixed",
        title: "Il suono segue le tue dita, non la ripetizione automatica",
        description:
          "Tenendo premuto un tasto, il suono partiva a raffica insieme ai caratteri ripetuti dal sistema: ora accompagna solo le pressioni vere. Suonano anche i tasti speciali e il blocco maiuscole, sia quando lo attivi sia quando lo disattivi, e l'audio si sblocca al primo tasto premuto dopo l'avvio, mentre prima poteva restare muto. Corretto anche uno scambio fra il suono della Z e quello del tasto < >.",
      },
      {
        tag: "fixed",
        title: "Salvataggi che non si pestano i piedi",
        description:
          "Salvataggio automatico, backup e file della sessione passano da un file temporaneo prima di sostituire quello vero. Il file temporaneo però aveva sempre lo stesso nome, e quando due salvataggi dello stesso file partivano quasi insieme (succedeva soprattutto con il file che ricorda la sessione) il risultato poteva mescolare i due contenuti, oppure il secondo salvataggio falliva. Ora ogni salvataggio usa un file temporaneo tutto suo e sul disco finisce sempre una versione intera.",
      },
      {
        tag: "fixed",
        title: "La pulizia del Markdown rispetta codice e formule",
        description:
          "Quando apri un file pieno di barre rovesciate, come quelli esportati da Perplexity, Lettera propone di crearne una copia pulita. La pulizia ora lascia intatti i blocchi di codice, il codice in linea e le formule matematiche, dove barre rovesciate e cancelletti sono legittimi, e un documento ricco di LaTeX non viene più scambiato per un'esportazione rovinata. Le tabelle schiacciate su una sola riga vengono ricostruite; se il conto di righe e colonne non torna, la riga resta com'era invece di uscire storpiata.",
      },
      {
        tag: "fixed",
        title: "La maniglia dei blocchi è sempre dove ti serve",
        description:
          "Con l'editor impostato su larghezza piena, la maniglia per trascinare i blocchi e l'icona per cambiarne il tipo scivolavano sopra il testo, coprendo i punti elenco. Ora il margine a sinistra della colonna di scrittura è sempre abbastanza largo da ospitarle, senza restringere la larghezza di lettura che hai scelto. In più seguono l'altezza del puntatore invece di restare ancorate alla prima riga del blocco: basta spostarsi a sinistra e te le ritrovi già sotto il mouse.",
      },
      {
        tag: "fixed",
        title: "Un foglio nuovo tiene subito quello che scrivi",
        description:
          "Aprendo una scheda nuova e cominciando a scrivere di getto, i primi caratteri potevano sparire entro mezzo secondo. Ora il foglio vuoto è pronto all'istante, e un clic in qualsiasi punto di una pagina vuota porta il cursore all'inizio.",
      },
      {
        tag: "improved",
        title: "Meno conferme inutili quando chiudi una scheda",
        description:
          "Un foglio nuovo rimasto vuoto si chiude senza chiederti se vuoi salvarlo, visto che non c'è niente da perdere. Un file già salvato che hai svuotato chiede invece ancora conferma, perché cancellarne il testo è una modifica che potresti voler tenere. E Cmd+W non apre più due finestre di conferma identiche una sopra l'altra.",
      },
      {
        tag: "fixed",
        title: "Cmd+, apre le Impostazioni anche mentre scrivi",
        description:
          "Con il cursore nel testo, Cmd+, (Ctrl+, su Windows e Linux) attivava il pedice invece di aprire le Impostazioni. Ora apre sempre le Impostazioni; pedice e apice restano nella barra di formattazione che compare selezionando il testo. Il pannello delle scorciatoie, inoltre, si apre sopra le altre finestre invece di finirci sotto.",
      },
    ],
  },
  {
    version: "0.2.22",
    date: "2026-08-05",
    highlights: [
      {
        tag: "new",
        title: "Una finestra di benvenuto al primo avvio",
        description:
          "Al primo avvio Lettera si presenta con una finestra divisa in due: a sinistra sei passi guidati (lingua, tema e colore d'accento, carattere e dimensione, interlinea, spazio tra i paragrafi, larghezza della colonna, cartella dei testi e obiettivo di parole al giorno), a destra un foglio d'esempio che cambia in tempo reale mentre scegli. Il foglio è modificabile: puoi scriverci dentro e vedere subito come si legge il tuo testo, con parole, caratteri e minuti di lettura in fondo. L'ultimo passo riepiloga cosa sa fare Lettera, dalla tavolozza dei comandi alla vista affiancata. Puoi riaprirla quando vuoi da Impostazioni, dalla tavolozza dei comandi o dal menu Strumenti.",
      },
      {
        tag: "new",
        title: "Le modalità di scrittura si provano invece di leggerle",
        description:
          "Un passo della finestra di benvenuto è dedicato alle modalità: Focus, Focus sui dialoghi, Senza distrazioni, Macchina da scrivere e Modalità Schede. Accendendole nell'elenco a sinistra il foglio accanto reagisce davvero: il testo si sbiadisce attorno al punto in cui scrivi, restano accese solo le battute fra virgolette, la pagina si spoglia dei comandi, compare la riga di scrittura fissa a mezza pagina, il testo diventa una scheda impaginata. Si vede anche come si combinano: le prime tre sono alternative fra loro, la macchina da scrivere si somma a qualsiasi di esse, e in Modalità Schede le modalità di scrittura restano in pausa.",
      },
      {
        tag: "improved",
        title: "La finestra di benvenuto appare una volta anche a chi aggiorna",
        description:
          "Non è riservata alle installazioni nuove: al primo avvio di questa versione si apre una volta sola anche se Lettera ce l'avevi già, così puoi vedere le novità e sistemare tipografia e modalità senza cercarle nelle Impostazioni. Le tue impostazioni non vengono toccate: la finestra parte da quelle che hai già scelto e cambia solo quello che decidi tu. Dal secondo avvio in poi non si rivede più, a meno che non la richiami tu.",
      },
      {
        tag: "improved",
        title: "Il vecchio tour a fumetti è stato rimosso",
        description:
          "Il tour in cinque passi che evidenziava i pulsanti dell'interfaccia ha lasciato il posto alla nuova finestra di benvenuto, che spiega le stesse cose ma ti fa anche configurare l'editor prima di iniziare.",
      },
    ],
  },
  {
    version: "0.2.21",
    date: "2026-08-04",
    highlights: [
      {
        tag: "fixed",
        title: "Card Mode: il testo si rimpicciolisce davvero invece di sforare",
        description:
          "Il ridimensionamento automatico ora misura la card come viene disegnata sullo schermo, non una copia approssimata: se il testo rischia di uscire dai margini viene ridotto del minimo necessario, fino al font minimo impostato (7 punti di default). Solo quando nemmeno il minimo basta la card resta segnalata in rosso con il pulsante per ridistribuire il testo, che ora è di nuovo visibile sotto la card.",
      },
      {
        tag: "improved",
        title: "Card Mode: titolo, numero di pagina e piè di pagina nella zona di sicurezza",
        description:
          "Titolo, numero di pagina e piè di pagina non sono più incollati ai bordi: stanno dentro i margini di sicurezza della card, allineati al testo, e il corpo del testo si accorcia di conseguenza. I margini predefiniti del formato 9:16 seguono ora l'area sicura delle storie di Instagram, simmetrica sopra e sotto, e i livelli Compatto/Normale/Ampio sono proporzionati al formato scelto.",
      },
      {
        tag: "improved",
        title: "Card Mode: stesse proporzioni ovunque",
        description:
          "Margini, corpo del testo e spaziature scalano con la dimensione della card: anteprima nell'editor, panorama, modalità presentazione ed esportazione mostrano ora esattamente la stessa impaginazione.",
      },
    ],
  },
  {
    version: "0.2.20",
    date: "2026-08-03",
    highlights: [
      {
        tag: "fixed",
        title: "Sincronizzazione: chiuso un difetto di sicurezza",
        description:
          "Un dispositivo collegato al tuo spazio poteva far scrivere a Lettera un file fuori dalla cartella di sincronizzazione, scegliendo un identificativo di documento costruito ad arte. Ora un documento con un identificativo non valido viene rifiutato. La chiave privata del dispositivo, inoltre, nasce leggibile solo dal tuo utente: prima lo diventava un istante dopo essere stata scritta.",
      },
    ],
  },
  {
    version: "0.2.19",
    date: "2026-08-03",
    highlights: [
      {
        tag: "new",
        title: "Lettera arriva su Windows e Linux",
        description:
          "Oltre al Mac, ogni versione porta ora un installer per Windows e i pacchetti .deb, .rpm e AppImage per Linux a 64 bit, con lo stesso aggiornamento automatico. L'installer Windows non è firmato con un certificato commerciale: al primo avvio SmartScreen mostra un avviso, da cui si prosegue con «Ulteriori informazioni» e «Esegui comunque». I pacchetti Linux richiedono Ubuntu 24.04, Debian 13 o distribuzioni di pari età; su Linux l'aggiornamento automatico funziona con l'AppImage.",
      },
      {
        tag: "fixed",
        title: "Doppio clic su un file fuori dal Mac",
        description:
          "Su Windows e Linux aprire un .md dal gestore file lasciava l'editor vuoto: quelle due piattaforme passano il percorso come argomento del processo anziché come evento di sistema, e Lettera non lo leggeva.",
      },
      {
        tag: "new",
        title: "Vault",
        description:
          "Puoi scegliere una cartella vault: i file al suo interno vengono riconosciuti come tali, mentre i file aperti fuori dal vault restano ospiti — si salvano normalmente, con un segno discreto sulla scheda. Sincronizzazione tra dispositivi e versionamento dei file di vault arriveranno in un aggiornamento successivo.",
      },
      {
        tag: "improved",
        title: "Impostazioni riunite in «Vault e dati»",
        description:
          "Salvataggio, sincronizzazione e backup vivono ora in un'unica sezione, nell'ordine in cui li si incontra: prima il vault, poi il salvataggio, la sincronizzazione tra dispositivi e i backup.",
      },
      {
        tag: "improved",
        title: "Ritirata la sincronizzazione via cartella cloud",
        description:
          "Le impostazioni non passano più da una cartella Dropbox o iCloud: vengono importate un'ultima volta e conservate con Lettera, in attesa della sincronizzazione tra dispositivi collegati. Impostazioni → Vault e dati spiega dov'è finita la vecchia cartella. Per ora la sincronizzazione delle impostazioni tra dispositivi non è disponibile: la sincronizzazione P2P riguarda solo i documenti.",
      },
      {
        tag: "improved",
        title: "Le lingue della comunità hanno una nuova casa",
        description:
          "Non arrivano più dalla cartella cloud: vengono lette dalla cartella locales/ nella configurazione di Lettera e, se hai un vault, anche da .lettera/locales al suo interno. Le traduzioni che avevi nella vecchia cartella cloud vengono copiate al primo avvio e restano disponibili anche se scegli un vault in un secondo momento. L'elenco compare correttamente anche nella finestra Impostazioni.",
      },
    ],
  },
  {
    version: "0.2.18",
    date: "2026-08-02",
    highlights: [
      {
        tag: "new",
        title: "Sincronizzazione P2P tra dispositivi",
        description:
          "Impostazioni → Sincronizzazione permette di creare uno space e collegare altri dispositivi incollando lo Space ID. I documenti vengono replicati direttamente tra i dispositivi su una rete crittografata, senza server centrale, e le modifiche fatte contemporaneamente su più dispositivi si uniscono senza conflitti.",
      },
      {
        tag: "new",
        title: "Sincronizzazione ripresa all'avvio",
        description:
          "Lo space a cui sei collegato viene ricordato: alla riapertura dell'app la sincronizzazione riparte da sola. Il pulsante \"Interrompi sincronizzazione\" la disattiva e dimentica lo space.",
      },
      {
        tag: "new",
        title: "Documenti sincronizzati cifrati end-to-end",
        description:
          "Il contenuto dei documenti viaggia cifrato con una chiave derivata dal tuo Space ID, che non viene mai trasmesso in rete. Chi osserva il traffico non può leggere i tuoi documenti né iniettare modifiche.",
      },
      {
        tag: "new",
        title: "Rotazione della chiave dello space",
        description:
          "Se il tuo Space ID finisce nelle mani sbagliate, il pulsante \"Ruota la chiave dello space\" ne genera uno nuovo e revoca i precedenti: i vecchi ID smettono di funzionare e i dispositivi vanno ricollegati con il nuovo.",
      },
      {
        tag: "improved",
        title: "Sincronizzazione di documenti di qualsiasi dimensione",
        description:
          "I documenti vengono inviati suddivisi in parti e ricomposti a destinazione con verifica di integrità, quindi anche i testi lunghi si sincronizzano senza limiti pratici.",
      },
      {
        tag: "improved",
        title: "Indicatore di sincronizzazione più chiaro",
        description:
          "L'icona nella barra del titolo mostra quanti dispositivi sono collegati in tempo reale e distingue lo stato \"in attesa di altri dispositivi\" da quello connesso.",
      },
      {
        tag: "fixed",
        title: "Etichette della sezione Sincronizzazione",
        description:
          "La voce di menu mostrava il codice interno \"settings.tabs.sync\" invece del nome tradotto. Ora la sezione è tradotta in italiano e inglese.",
      },
      {
        tag: "fixed",
        title: "Nome dei file immagine scaricati da URL senza percorso",
        description:
          "Scaricando un'immagine da un indirizzo senza percorso (es. https://esempio.it/) il file prendeva il nome dal dominio. Ora ricade correttamente sul nome predefinito.",
      },
    ],
  },
  {
    version: "0.2.17",
    date: "2026-07-23",
    highlights: [
      {
        tag: "fixed",
        title: "Callout con titolo ora riconosciuti",
        description:
          "I callout scritti nello stile \"> [!warning] Titolo\" (con testo dopo il tipo) venivano mostrati come citazione grezza invece che come riquadro colorato. Il titolo ora viene mantenuto in grassetto dentro il callout.",
      },
      {
        tag: "fixed",
        title: "Note a piè di pagina con etichette non numeriche",
        description:
          "Riferimenti come \"[^nota-rischio]\" non venivano riconosciuti come note. Ora qualsiasi etichetta alfanumerica funziona, con numerazione visibile sempre corretta, e il testo della nota supporta grassetto, codice e link.",
      },
      {
        tag: "fixed",
        title: "Colonne di layout affiancate correttamente",
        description:
          "I blocchi \"::: layout-row\" / \"::: layout-column\" venivano impilati uno sotto l'altro invece di stare fianco a fianco.",
      },
      {
        tag: "fixed",
        title: "Checklist annidate mostrano di nuovo la casella",
        description:
          "Le liste \"- [ ]\" / \"- [x]\" annidate dentro altre liste o citazioni perdevano la casella di spunta e diventavano punti elenco semplici.",
      },
    ],
  },
  {
    version: "0.2.15",
    date: "2026-07-15",
    highlights: [
      {
        tag: "new",
        title: "Suoni di digitazione e ambientali funzionanti",
        description:
          "I suoni in Impostazioni → Esperienza ora funzionano davvero: feedback di digitazione (Typewriter, Mechanical, Click) e audio ambientale (Pioggia, Foresta, Rumore bianco) sono sintetizzati in tempo reale, senza file da scaricare.",
      },
      {
        tag: "new",
        title: "Creazione progetti Binder dalla sidebar",
        description:
          "Con una cartella di lavoro aperta, il nuovo pulsante \"Crea progetto\" (o il comando in palette) genera il manifest del progetto e apre subito la Compilazione. I file aggiunti in seguito alla cartella vengono rilevati automaticamente.",
      },
      {
        tag: "new",
        title: "Quattro nuovi temi",
        description:
          "Nord, Dracula, Carta e Solarized scuro si aggiungono ai temi esistenti, insieme ai nuovi colori accent Arancione e Rosa.",
      },
      {
        tag: "new",
        title: "Lingue della comunità",
        description:
          "Le traduzioni aggiuntive salvate nella cartella sync sotto locales/ (es. de.json) vengono ora caricate e proposte in Impostazioni → Lingua.",
      },
      {
        tag: "improved",
        title: "Export Word più fedele",
        description:
          "L'esportazione DOCX applica lo stile scelto (Classico/Moderno) e ora include tabelle, elenchi annidati e numerati, elenchi attività, note a piè di pagina, callout e titoli fino a H6.",
      },
      {
        tag: "fixed",
        title: "Colore accent Turchese corretto",
        description:
          "Il colore accent Turchese mostrava una tonalità arancione: ora è davvero turchese (l'arancione resta disponibile come nuovo accent dedicato).",
      },
    ],
  },
  {
    version: "0.2.14",
    date: "2026-07-14",
    highlights: [
      {
        tag: "new",
        title: "Inserimento immagini da file, URL o segnaposto",
        description:
          "Dal menu comandi (\"/\") è ora possibile inserire un'immagine da file locale, da un URL (scaricandone una copia locale o collegandola online) oppure aggiungere un segnaposto ridimensionabile per continuare a scrivere sapendo già dove apparirà l'immagine.",
      },
    ],
  },
  {
    version: "0.2.12",
    date: "2026-07-06",
    highlights: [
      {
        tag: "new",
        title: "Copia rapida dei blocchi di codice",
        description:
          "I blocchi di codice presentano ora un pulsante di copia visibile al passaggio del mouse per copiare rapidamente l'intero codice negli appunti.",
      },
      {
        tag: "fixed",
        title: "Riavvio post-aggiornamento corretto",
        description:
          "Risolto un errore nel caricamento del modulo di riavvio che poteva bloccare l'applicazione subito dopo l'installazione di un aggiornamento.",
      },
    ],
  },
  {
    version: "0.2.10",
    date: "2026-07-05",
    highlights: [
      {
        tag: "improved",
        title: "Chiusura split più leggera",
        description:
          "Chiudere una vista divisa non copia più inutilmente l'elenco delle schede, rendendo l'operazione più rapida.",
      },
    ],
  },
  {
    version: "0.2.9",
    date: "2026-07-05",
    highlights: [
      {
        tag: "fixed",
        title: "Avvio pulito aprendo un file da Finder",
        description:
          "Il doppio clic su un file .md non mostra più per un istante una scheda vuota prima di caricare il documento.",
      },
      {
        tag: "improved",
        title: "Meno lavoro superfluo in vista singola",
        description:
          "L'editor non calcola né renderizza più il pannello secondario quando la vista divisa è disattivata.",
      },
    ],
  },
  {
    version: "0.2.7",
    date: "2026-07-04",
    highlights: [
      {
        tag: "fixed",
        title: "Contenuti HTML salvati più sicuri",
        description:
          "I documenti HTML vengono sanificati anche al caricamento, non solo durante l'importazione.",
      },
      {
        tag: "fixed",
        title: "CSP e schema localfile rafforzati",
        description:
          "La Content Security Policy della webview è più restrittiva; lo schema localfile:// e il controllo aggiornamenti espongono una superficie ridotta.",
      },
      {
        tag: "fixed",
        title: "Esportazione PDF più sicura",
        description:
          "L'HTML generato per l'esportazione PDF è ora blindato e non contiene più percorsi locali hardcoded.",
      },
    ],
  },
  {
    version: "0.2.5",
    date: "2026-07-04",
    highlights: [
      {
        tag: "new",
        title: "Pannello impostazioni tabella",
        description:
          "Il sottomenu aspetto tabella è stato sostituito da un pannello dedicato nella sidebar con controlli granulari su densità, bordi e colori.",
      },
      {
        tag: "fixed",
        title: "Colore celle preservato con annulla",
        description:
          "Il colore di sfondo di celle e intestazioni resta corretto anche dopo undo/redo.",
      },
      {
        tag: "fixed",
        title: "Tabella non ruba più il focus",
        description:
          "Interagire con una tabella non forza più il cambio di scheda nella sidebar né sottrae il focus alla digitazione.",
      },
      {
        tag: "new",
        title: "Incolla LaTeX come formula",
        description:
          "Incollare del LaTeX puro nell'editor lo converte automaticamente in un nodo matematico.",
      },
      {
        tag: "fixed",
        title: "Ridimensionamento finestra più stretto",
        description:
          "La finestra può ora essere ristretta ulteriormente per un uso comodo in split-screen.",
      },
    ],
  },
  {
    version: "0.2.4",
    date: "2026-07-01",
    highlights: [
      {
        tag: "new",
        title: "Stili tabella personalizzabili",
        description:
          "Ogni tabella ha ora una densità (compatta / normale / prosa) e uno stile di bordi (tutti / solo orizzontali / nessuno) impostabili dal menu della tabella.",
      },
      {
        tag: "fixed",
        title: "Preset tabella visibili in editor",
        description:
          "Densità e bordi scelti per una tabella ora si vedono subito mentre scrivi, non solo dopo il salvataggio o l'esportazione.",
      },
      {
        tag: "fixed",
        title: "Struttura e Statistiche aggiornate al cambio scheda",
        description:
          "I pannelli Struttura e Statistiche nella sidebar restavano fermi sul documento della scheda precedente; ora si aggiornano subito quando cambi scheda.",
      },
      {
        tag: "fixed",
        title: "Data corretta in \"Novità\"",
        description:
          "Il dialogo Novità mostrava sempre la data dell'ultima voce di changelog scritta a mano; ora mostra la data reale della build in uso.",
      },
      {
        tag: "improved",
        title: "Handle di blocco più leggibile",
        description:
          "L'handle di trascinamento nel margine sinistro non si sovrappone più al testo del blocco.",
      },
    ],
  },
  {
    version: "0.2.2",
    date: "2026-06-11",
    highlights: [
      {
        tag: "new",
        title: "Notifica aggiornamenti in-app",
        description:
          "Lettera controlla in background la presenza di nuove versioni all'avvio e mostra un banner discreto con un pulsante per aggiornare e riavviare.",
      },
    ],
  },
  {
    version: "0.2.0",
    date: "2026-06-11",
    highlights: [
      {
        tag: "improved",
        title: "Apertura file istantanea",
        description:
          "L'editor non si rimonta più al cambio scheda: il cambio tra file è ora immediato, senza la girandola macOS.",
      },
      {
        tag: "fixed",
        title: "Frontmatter YAML preservato",
        description:
          "I blocchi --- ... --- nei file Markdown vengono estratti prima del parsing e riscritti intatti al salvataggio.",
      },
      {
        tag: "improved",
        title: "Rinomina sincronizzata nelle schede",
        description:
          "Rinominare un file dalla sidebar o da Finder aggiorna immediatamente il percorso e il titolo nelle schede aperte.",
      },
      {
        tag: "improved",
        title: "Backup dei file non salvati",
        description:
          "I file 'senza titolo' con contenuto vengono inclusi nei backup automatici come scratch_<titolo>.md.",
      },
      {
        tag: "improved",
        title: "Scorciatoie personalizzabili",
        description:
          "Clicca qualsiasi scorciatoia nel pannello Impostazioni per riassegnarla; rilevamento conflitti incluso.",
      },
      {
        tag: "fixed",
        title: "Palette comandi e dialogo compilazione",
        description:
          "La palette non esce più dallo schermo su viewport piccoli; il dialogo di compilazione non viene tagliato.",
      },
    ],
  },
  {
    version: "0.1.0",
    date: "2026-04-16",
    highlights: [
      {
        tag: "new",
        title: "Card Presenter mode",
        description:
          "Present your cards fullscreen with speaker notes, a live timer, and ← → navigation.",
      },
      {
        tag: "new",
        title: "Native menu bar",
        description:
          "Full File / Edit / View / Window / Help menus with keyboard shortcuts on macOS.",
      },
      {
        tag: "new",
        title: "PDF export for Card Mode",
        description:
          "Export your cards as a PDF slide deck, ready to share or print.",
      },
      {
        tag: "new",
        title: "Global Command Palette",
        description:
          "The palette now works from the Start Screen and is independent of the editor instance.",
      },
      {
        tag: "improved",
        title: "Distraction-free mode",
        description:
          "Edge-threshold reveal replaces hover detection; pane tabs are now hidden as well.",
      },
      {
        tag: "improved",
        title: "Document Outline",
        description:
          "Scroll-spy highlighting for the active heading, plus collapsible H2 → H3 chevrons.",
      },
      {
        tag: "improved",
        title: "Find & Replace accessibility",
        description:
          "Full ARIA labels, proper tab order, and a live-region match count for screen readers.",
      },
      {
        tag: "improved",
        title: "Reduced motion",
        description:
          "Honors the OS `prefers-reduced-motion` setting globally, across Framer Motion and CSS.",
      },
      {
        tag: "improved",
        title: "Sidebar polish",
        description:
          "Mini-toolbar (new file / folder, sort, collapse), F2 rename, and a Recent section.",
      },
      {
        tag: "fixed",
        title: "Drag-handle noise",
        description:
          "Removed stray console logging from the block drag lifecycle.",
      },
    ],
  },
];
