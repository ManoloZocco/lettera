# Prestazioni nell'uso

Diario del lavoro sulle prestazioni di Lettera dopo l'avvio: scrittura,
documenti lunghi, memoria, CPU a riposo. Il diario dell'avvio è in
[avvio.md](avvio.md).

Macchina obiettivo: MacBook Air M1 (MacBookAir10,1), 8 GB di RAM, macOS 27.2.
Se Lettera va bene qui, va bene quasi ovunque.

## Metodo

Lo strumento è il banco dell'avvio (`~/dev/lettera-launch-bench`), con due
script nuovi:

- `uso.sh` apre un documento con la build, mette il cursore in fondo e
  scrive 100 tasti, uno ogni 80 ms (circa 150 parole al minuto). Per ogni
  tasto misura il tempo dal `keydown` al fotogramma dopo l'aggiornamento
  (`requestAnimationFrame`, poi un messaggio su `MessageChannel`) e i buchi
  fra fotogrammi oltre 20 ms. Prende la memoria (MEM di `top`, cioè
  l'impronta fisica) dell'app e dei suoi processi WebKit a 7 s e a 17 s, e la
  CPU a riposo in 8 campioni di un secondo da 20 s. Conta anche chi chiama
  `requestAnimationFrame` e i timer mentre l'app è ferma, e le animazioni
  attive. Cinque lanci più uno di riscaldamento; ogni lancio parte dalla
  configurazione di riferimento e da una copia nuova del documento.
- `riposo.sh` misura la CPU a riposo in quattro stati (cursore
  nell'editor, nessun fuoco, app dietro un'altra, finestra ridotta),
  compreso WindowServer, che compone le finestre sullo schermo.

Documenti: `capitolo.md` (1.300 parole), `romanzo-30k.md` e
`romanzo-150k.md` (30 e 150 mila parole), generati da
`genera-documenti.py` con prosa finta, titoli, dialoghi, corsivi.

I tempi dei tasti sono in millisecondi interi: WebKit arrotonda
`performance.now()` al millisecondo.

## Base: 0.2.74 con le correzioni dell'avvio (02/12, serie `u1`)

Mediane di cinque lanci.

| | capitolo | 30 mila | 150 mila |
|---|---|---|---|
| Documento aperto (s dal clic) | 0,79 | 0,84 | 1,31 |
| Latenza del tasto, mediana (ms) | 10 | 13 | 14 |
| Latenza del tasto, p95 (ms) | 18 | 18 | 21 |
| Latenza del tasto, massima (ms) | 24 | 30 | 58 |
| Fotogrammi oltre 50 ms in 8 s di scrittura | 0 | 0 | 3 |
| Memoria dopo l'apertura (MB) | 238 | 242 | 297 |
| Memoria dopo 100 tasti (MB) | 273 | 278 | 330 |
| CPU a riposo (somma dei processi, %) | 6,0 | 6,0 | 5,3 |

- La scrittura è già veloce: anche a 150 mila parole il tasto arriva sullo
  schermo in 14 ms. Il guaio dei documenti lunghi sono i 3 fotogrammi oltre
  50 ms ogni 8 s di scrittura (ipotesi da verificare: la serializzazione
  dell'intero documento, al più ogni 2 s mentre si scrive).
- Memoria: l'app pesa 40 MB, il resto è WebKit. Nella somma ci sono due
  processi WebContent: il secondo è la finestra delle Impostazioni creata in
  anticipo 2 s dopo l'avvio.
- A riposo la pagina non chiama né timer né `requestAnimationFrame` e non ha
  animazioni: il 6% di CPU viene da WebKit (processo dell'app, WebContent e
  GPU) con il cursore che lampeggia.

## Ricerca (02/12)

Quattro ricerche in parallelo su fonti pubbliche (issue e PR su GitHub, bug di
WebKit, forum di ProseMirror, documentazione). Gran parte di ciò che
propongono Lettera lo fa già: contenuto nello store dopo una pausa, conteggio
parole e decorazioni (tabelle, codice) incrementali, `shouldRerenderOnTransaction`
spento, dialoghi e librerie pesanti caricati quando servono, comandi Rust
asincroni. Restano da misurare, in ordine:

1. **Finestra trasparente con vibrancy** (`transparent: true`, `apply_vibrancy`):
   macOS ricompone la finestra a ogni fotogramma anche a pagina ferma.
   Tauri #15471, M5 Pro: GPU a circa 620 mW contro 75 mW senza trasparenza.
2. **Finestra delle Impostazioni creata in anticipo**: un processo WebContent
   in più per tutta la sessione.
3. **Serializzazione dell'intero documento** durante la scrittura
   (`getHTML()` nel flush): Nextcloud Text, da 981 a 67 ms per tasto con
   una cache per blocco (nextcloud/text#9525).
4. **Sostituzioni di testo di macOS** in WKWebView
   (`WebAutomaticTextReplacementEnabled`): lavoro sincrono sul thread
   principale a ogni carattere, proporzionale alle sostituzioni dell'utente.
5. **Modalità dialoghi**: ricalcola tutte le decorazioni a ogni tasto
   (`DialogueFocus.ts`), solo quando è accesa.
6. **Parsing Markdown all'apertura**: tokenizer di `marked` che diventano
   quadratici (tiptap#8458).
7. Minori: lingua dell'interfaccia non attiva nel bundle (circa 70 KB),
   target di build moderno, compressione brotli degli asset (circa 9 ms).

Scartati, con le fonti nelle ricerche: cache del bytecode in WKWebView (non
esiste, WebKit 194047), `WKProcessPool` (senza effetto da macOS 12),
`panic = "abort"`, allocatori alternativi, React 19 (21-33 KB gzip in più
senza guadagni misurati per un'app solo client), `content-visibility` su
WebKit (bug aperti nell'editing).

## Varianti del 02/12 notte

Build dallo stesso ramo (`perf/uso`, sopra la 0.2.75), una modifica per
volta: `u-base` (com'è), `u-opaca` (finestra non trasparente, senza
vibrancy), `u-noprewarm` (senza la finestra delle Impostazioni creata in
anticipo), `u-html` (HTML del documento per blocchi).

### CPU a riposo: la finestra trasparente

`riposo.sh`, capitolo, 8 campioni di un secondo, mediana di tre lanci;
somma di processo dell'app, WebContent e GPU, in % di un core.

| Stato | u-base (trasparente) | u-opaca |
|---|---|---|
| Cursore nell'editor (lampeggia) | 4,3 | 1,2 |
| Finestra davanti, niente fuoco | 1,1 | 1,8 |
| Un'altra app davanti | 1,1 | 1,4 |
| Finestra ridotta nel Dock | 1,8 | 1,8 |

- Con il cursore nell'editor, cioè quasi sempre mentre si scrive, la
  finestra opaca toglie circa tre quarti del lavoro: il processo dell'app
  passa da 1,0 a 0,07, WebContent da 2,0 a 0,1. A ogni lampeggio del cursore
  una finestra trasparente costringe WebKit a ridisegnare e ricomporre molto
  di più (tauri-apps/tauri#15471).
- Negli altri stati le differenze stanno sotto il punto e cambiano da un
  lancio all'altro (il processo GPU oscilla fra 0,4 e 1,1).
- La vibrancy non si vedeva: body e barra laterale hanno sfondi pieni. Gli
  screenshot della finestra trasparente e di quella opaca, a 3 s dal lancio,
  sono uguali; con la finestra opaca manca solo il fotogramma grigio vuoto
  che compariva prima della pagina.
- WindowServer non si può attribuire: stanotte stava sul 40-45% per le altre
  finestre aperte (terminale), in tutti gli stati e con tutte le build.

Decisione: finestre opache su macOS (`tauri.macos.conf.json`); su Windows
resta la trasparenza con Mica.

### Memoria: la finestra delle Impostazioni creata in anticipo

`uso.sh`, capitolo, mediane di 5 lanci, in MB.

| | u-base | u-noprewarm |
|---|---|---|
| Dopo l'apertura | 224 | 186 |
| Dopo 100 tasti | 261 | 223 |

La finestra nascosta costa 37-38 MB (un processo WebContent in più) per
tutta la sessione. Senza, la prima apertura delle Impostazioni deve creare la
webview e caricare la pagina: non ancora misurato. Decide l'utente.

### Documento lungo: chi ferma i fotogrammi

Nel romanzo da 150 mila parole, mentre si scrive, la pagina si ferma per
45-60 ms ogni 2,1 s esatti. Le chiamate IPC registrate lo spiegano: ogni 2 s
il salvataggio automatico chiede la data del file, poi passano circa 50 ms
prima di `atomic_write_file`. In quei 50 ms c'è `getHTML()` (9 ms di
mediana, 15 al massimo) e la conversione in Markdown con turndown del
documento intero (il resto).

Il salvataggio automatico scattava ogni 2 s anche senza pause: il timer
partiva alla prima modifica non salvata e non ripartiva ai tasti dopo,
mentre le Impostazioni promettono di salvare «dopo un periodo di
inattività».

| 150 mila parole, mediane di 5 | u-base | u-html |
|---|---|---|
| Latenza del tasto, mediana / p95 / max (ms) | 12 / 20 / 57 | 12 / 19 / 54 |
| Fotogrammi oltre 50 ms in 8 s | 3 | 0 |
| Fotogramma più lungo (ms) | 58 | 49 |

Correzioni:

- `src/lib/document-html.ts`: l'HTML del documento si rifà solo per i
  blocchi cambiati (stessa stringa di `getHTML()`, controllata nei test).
- `useAutoSave`: il salvataggio aspetta una pausa lunga quanto
  l'intervallo, e comunque non più di 30 s dalla prima modifica non salvata.
- `session.json` non si riscrive ogni 2 s se la sessione non cambia.

Da misurare con la build che le contiene tutte (`u-tutto`): la serie
finale si è fermata alle 2:34 perché il Mac si è bloccato e gli schermi si
sono spenti (la cattura dei fotogrammi aspetta una finestra visibile).

### Aprire un romanzo: il parsing del Markdown era quadratico

Aprire il romanzo da 150 mila parole costava circa 0,5 s più di quello da 30
mila, cioè dieci volte tanto per un testo cinque volte più lungo. Con
JavaScriptCore (bun) sullo stesso Mac, `marked` con le estensioni di
Lettera:

| Paragrafi (caratteri) | marked senza estensioni | con le estensioni, prima | dopo |
|---|---|---|---|
| 500 (232 mila) | 15 ms | 38 ms | 14 ms |
| 1.000 (471 mila) | 23 ms | 122 ms | 25 ms |
| 2.000 (938 mila) | 43 ms | 428 ms | 50 ms |

Le estensioni di blocco delle note (`[^n]:`) e delle colonne (`:::`)
cercavano il loro segno nel resto del documento fino alla fine, a ogni
blocco (lo stesso caso di tiptap#8458). La ricerca ora si ferma alla prima
riga vuota (`startInParagraph`): l'HTML prodotto è identico byte per byte
sui documenti di prova. Il guadagno nell'apertura dentro l'app è da misurare
con `u-tutto`.
