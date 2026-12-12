# Avvio: diario delle prestazioni

Obiettivo: dal clic sull'icona al momento in cui si può scrivere, Lettera deve
essere la prima, sul Mac, fra gli editor di testo. Qui finiscono le misure, le
modifiche provate (anche quelle scartate) e il loro effetto.

## Come si misura

Macchina: MacBook Air M1, 8 GB, macOS 27.2, alimentazione collegata, con le
app di tutti i giorni aperte (browser, terminale). Lettera è una build release
(`lto`, `codegen-units = 1`) installata in `/Applications`.

Strumenti (fuori dalla repo, in `~/dev/lettera-launch-bench/`):

- `launch.swift` apre l'app come un clic nel Dock (`NSWorkspace`), registra
  quando compare la finestra (`CGWindowList`) e la cattura con ScreenCaptureKit
  circa 15 volte al secondo.
- `benchhook.dylib` è una libreria che il lanciatore inietta con
  `DYLD_INSERT_LIBRARIES`. Funziona solo con Lettera, che non ha l'hardened
  runtime, e l'app non va modificata. Registra i momenti dell'avvio dentro il
  processo: AppKit, finestra, WKWebView, richieste agli schemi `tauri://` e
  `ipc://`, risposte IPC, e dalla pagina primo fotogramma, nodo dell'editor,
  fuoco e mark di `perf-monitor`. Su richiesta preme anche dei tasti
  dall'interno del processo, come se arrivassero dalla tastiera.
- `misura.sh <app> <etichetta> <modalità>` applica sempre lo stesso protocollo,
  `analizza.py` allinea tutto su un'unica linea del tempo.

Definizioni:

- **Finestra**: la finestra dell'app compare sullo schermo.
- **Pronta (fotogrammi)**: il contenuto della finestra smette di cambiare
  (soglia dell'1% dei pixel, riferimento il fotogramma a 3 s). È la colonna
  della tabella di partenza.
- **Tasto accettato**: l'app riceve un tasto ogni 50 ms; è il primo tasto da
  cui in poi tutti finiscono nel documento, nell'ordine giusto. Solo per
  Lettera: le altre app hanno l'hardened runtime, e per mandare tasti
  dall'esterno il terminale avrebbe bisogno del permesso di Accessibilità.

A caldo: sei lanci di fila a 3 s di distanza, il primo scartato, mediana di
cinque. A freddo: `sudo purge` prima di ogni lancio, mediana di tre. Tutti i
tempi sono in secondi dal clic.

Limiti noti dello strumento:

- La cattura dei fotogrammi parte circa 200 ms dopo la comparsa della
  finestra, perché `SCShareableContent` è lento: le fasi «finestra grigia» e
  «lampo bianco» si vedono nei tempi interni, non nei fotogrammi.
- WebKit non mette nelle Resource Timing le risorse servite da `tauri://`:
  le richieste le registra la libreria, lato nativo.
- La libreria non sposta le mediane: 0,770 con la libreria e 0,786 senza
  sulla 0.2.68, 0,788 e 0,775 sulla build di controllo. Una prima versione,
  che enumerava tutte le classi Objective-C, aggiungeva 50 ms alla creazione
  della webview ed è stata tolta.

## 29/11/2026, sera: punto di partenza

A caldo, mediana di 5 (fra parentesi minimo e massimo):

| App | Finestra | Pronta (fotogrammi) | Tasto accettato |
|---|---|---|---|
| Lettera 0.2.68 (CI), foglio bianco | 0,351 | 0,786 (0,730–0,819) | 0,775 (0,759–0,834) |
| Lettera, build locale di main (0.2.70) | 0,364 | 0,775 (0,768–0,851) | – |
| Note (ultima nota) | 0,853 | 1,211 (1,184–1,231) | – |
| Obsidian (ultimo vault) | 0,456 | 0,713 (0,693–0,722) | – |

La build locale si comporta come quella della CI, quindi fa da «prima» per le
modifiche. Stasera Obsidian è più rapido che nella misura del pomeriggio
(0,82 → 0,71) e batte Lettera di 70 ms: i confronti vanno fatti nella stessa
sessione. A freddo resta per ora la misura del pomeriggio (Lettera 1,65,
Note 2,14, Obsidian 1,63): le serie a freddo con `sudo purge` chiedono Touch
ID e si faranno con le modifiche.

### Il tasto e i fotogrammi dicono la stessa cosa

Con un tasto ogni 50 ms, il primo tasto accettato arriva subito dopo il fuoco
nell'editor (fuoco a 0,74–0,80, tasto a 0,76–0,83). I tasti premuti prima
vanno persi, compresi quelli premuti con la finestra già visibile: WebKit li
consegna al `body` e nessuno li raccoglie. La stabilità visiva (0,786) cade
entro 50 ms dal tasto accettato. «Pronta» dei fotogrammi è quindi una buona
misura per Lettera; per Note e Obsidian resta una misura visiva.

A raffica (un tasto ogni 20 ms) una parte dei tasti premuti durante il
caricamento non si perde. Quando il processo della pagina è occupato, WebKit
li tiene in coda e li consegna dopo, all'editor se nel frattempo ha preso il
fuoco. Non si può contare su questo: dipende da cosa sta facendo la pagina in
quel momento.

## Scomposizione dell'avvio

Build di controllo (main, 0.2.70), foglio bianco, a caldo, mediane di 5
(`runs/base3-fasi.jsonl`).

| Fase | Fino a | Durata |
|---|---|---|
| launchd crea il processo | 0,018 | 18 ms |
| dyld carica il binario (24 MB) e i framework | 0,055 | 37 ms |
| `main` Rust fino al ciclo degli eventi (`NSApplication sharedApplication`) | 0,069 | 14 ms |
| creazione di `NSApplication` (WindowServer, LaunchServices) | 0,133 | 64 ms |
| `Builder::build` di Tauri: menu, plugin, stato | 0,195 | 62 ms |
| `finishLaunching` di AppKit fino a `didFinishLaunching` | 0,247 | 52 ms |
| Tauri crea la finestra (tao) | 0,282 | 35 ms |
| WKWebView creata, richiesta la pagina | 0,300 | 18 ms |
| setup di Lettera (log, vibrancy) e `window.show()` | 0,340 | 40 ms |
| **finestra visibile** (grigia: è trasparente con vibrancy) | 0,371 | |
| processo WebContent pronto, inizia la navigazione | 0,425 | 125 ms dalla richiesta |
| HTML servito da `tauri://` | 0,429 | 4 ms |
| JS iniziale scaricato, analizzato ed eseguito (`bootstrap-start`) | 0,576 | 147 ms |
| primo render di React (`app-mount-end`); primo disegno a 0,610 | 0,614 | 38 ms |
| configurazione via IPC, documento nuovo, TipTap: nodo dell'editor nel DOM | 0,688 | 74 ms |
| `editor-ready` e fuoco nell'editor | 0,734 | 46 ms |
| **pronta** (barra di stato e ultimi ritocchi) | 0,788 | 54 ms |

Prima della pagina ci sono circa 0,3 s di lavoro nativo, e fino alla
creazione della webview è tutto in serie sul thread principale.

### Il lato nativo

Profili Time Profiler di un binario con i simboli (stesso codice,
`CARGO_PROFILE_RELEASE_STRIP=none`), tre lanci:

- `Builder::build` usa circa 20 ms di CPU, di cui 6 per `menu::build_menu`.
  Il resto dei 62 ms è attesa. Varia da un lancio all'altro: in un lancio su
  cinque il tratto menu→ciclo degli eventi dura 3–10 ms, ma `finishLaunching`
  si allunga di altrettanto. Sembra un'attesa su un servizio di sistema che
  prima o poi va pagata. Il menu Servizi (`setServicesMenu`) e
  `setActivationPolicy` sono stati misurati e sono istantanei.
- In `finishLaunching`, AppKit aggiunge al menu Modifica le voci di sistema e
  per farlo chiede `+[NSWritingToolsCoordinator isWritingToolsAvailable]`, che
  carica i framework di Writing Tools: 6–8 ms a caldo, 54 ms al primo lancio
  dopo l'installazione.
- Nella creazione della webview, `WebProcessPool::registerUserInstalledFonts`
  costa circa 20 ms: WebKit elenca i font installati dall'utente.
- Al primo fuoco nell'editor, WebKit chiede al sistema i candidati di testo
  (`requestCandidatesForSelectionIfNeeded`, `TISCreatePropertyInputSourceLanguages`,
  di nuovo Writing Tools): circa 15 ms sul thread principale, proprio quando
  arrivano i primi tasti.

### La pagina

Fra la fine del montaggio e il fuoco nell'editor la pagina fa molto lavoro che
non serve per scrivere la prima parola:

- **35 chunk JS** dopo il montaggio: i dialoghi chiusi (Impostazioni, Compila,
  Novità, banner degli aggiornamenti, tavolozza dei comandi, inserimento
  immagine, scorciatoie) si montano subito dopo il primo render, e con loro
  si caricano i loro chunk.
- **167 file audio** della tastiera (`sounds/cherry-mx-black/*.wav`) fra 0,65
  e 0,71, proprio mentre si crea l'editor.
- **4 font**: Inter, Literata, JetBrains Mono, Literata Italic. Per il foglio
  bianco basterebbero i primi due.
- **IPC**: la configurazione si legge con una catena di `invoke` in serie
  (`get_config_dir` → `load_settings` → quattro file JSON →
  `get_pending_open_files`). Solo dopo si crea il documento e si monta
  l'editor. In 3,7 s arrivano circa 40 risposte IPC.
- **IPC bloccato dalla CSP**: la prima `invoke` via `ipc://` fallisce («Load
  failed»), perché `connect-src` non contiene `ipc: http://ipc.localhost`.
  Tauri allora passa per tutta la sessione al canale di riserva
  `postMessage`, con le risposte rimandate come codice da eseguire
  (`window.__TAURI_INTERNALS__.runCallback(...)`).
- Due errori innocui nelle risposte: `plugin:log|log not allowed by ACL` e la
  cartella `locales` che non esiste.
- JS iniziale: `index` 877 KB, `vendor-tiptap` 617 KB, `vendor-react` e il CSS
  da 156 KB, tutti prima di `bootstrap-start`.

### Il lampo bianco

`index.html` dichiara `data-theme="light"` e il CSS di base è quello del tema
chiaro. Il tema dell'utente arriva da `useTheme`, cioè solo dopo che React ha
montato l'app. Su un Mac in modalità scura la finestra passa da grigio
(luminosità media 0,19) a bianco (0,88) a scuro (0,10). Aprendo un `.md` dal
Finder la finestra compare più tardi, quando la pagina è già bianca, e il
lampo è il primo fotogramma che si vede.

## Altri percorsi (0.2.68, a caldo, mediane di 5)

| Percorso | Finestra | Pronta | Note |
|---|---|---|---|
| Doppio clic su un `.md` (1 300 parole) | 0,442 | 0,955 | finestra 90 ms più tardi, già bianca; editor col fuoco a 0,904 |
| Doppio clic su un `.py` (445 righe) | 0,444 | 0,953 | **la vista codice non prende il fuoco**: per scrivere serve un clic |
| Avvio con la schermata iniziale | 0,366 | 1,344 | il contenuto comincia a comparire a 0,76, con un'animazione d'entrata a scaglioni che dura fino a 1,34 |
| Chiudere la finestra e riaprire dal Dock (3 lanci) | 0,320 | 0,705 | chiudere la finestra chiude l'app (`exit(0)` su `Destroyed`): la riapertura è un avvio nuovo |

## Piano

Una modifica alla volta, misurata con lo stesso protocollo (caldo e freddo),
tenuta solo se il guadagno supera il rumore (±30 ms fra una sessione e
l'altra, ±15 ms dentro una serie).

1. Tema giusto nel primo disegno: niente lampo bianco.
2. `ipc:` nella CSP: niente richiesta fallita, IPC sul canale veloce.
3. Rimandare a dopo il fuoco ciò che non serve per scrivere: dialoghi
   chiusi, campioni audio, servizi differiti, font del codice.
4. Configurazione in un colpo solo, disponibile prima del primo render di
   React: editor nel primo commit.
5. Un guscio statico in `index.html` che accetta i tasti prima di TipTap e
   glieli passa senza perdere caratteri né posizione del cursore.
6. Meno JS prima di `bootstrap-start`.
7. Lato nativo: confronto con un'app Tauri minima per sapere qual è il
   pavimento, poi interventi mirati.

## Registro dei tentativi

Ogni voce: data, modifica, build, misure prima/dopo, decisione. Le build sono
in `~/dev/lettera-launch-bench/builds/`, le serie in `runs/`.

### 29/11/2026 sera, serie `s1` (a caldo, mediane di 5)

| Build | Modifica | Pronta (fotogrammi) | Tasto accettato | Note |
|---|---|---|---|---|
| `base` | main (0.2.70), build locale | 0,788 (0,743–0,890) | 0,815 (0,751–0,871) | un fotogramma bianco (0,88) in ogni lancio |
| `tema` | tema dell'ultima sessione nel primo disegno (`public/boot.js`), tema applicato solo dopo la configurazione | 0,752 (0,715–0,782) | 0,811 (0,756–0,827) | tutti i fotogrammi scuri (0,09): niente lampo |

Decisione: `tema` si tiene (toglie il lampo, non peggiora). Manca la misura a
freddo.

La serie si è interrotta alla build `csp`: alle 22:55 lo schermo si è spento
e il Mac si è bloccato, la cattura dei fotogrammi è fallita e il lanciatore è
andato in crash. I numeri di `csp` presi mentre lo schermo si spegneva
(0,87–1,25) non valgono. Ora le serie girano con `caffeinate -d`, e il
lanciatore si ferma con un errore chiaro se non riceve fotogrammi.

Da misurare: `csp` (ipc nella CSP), `differiti` (dialoghi chiusi, suoni,
backup, aggiornamenti e sincronizzazione dopo il fuoco), `anticipati` (tasti
premuti prima dell'editor conservati da `boot.js` e consegnati all'editor;
vista codice col fuoco all'apertura), `finale` (in più: su Mac chiudere la
finestra la nasconde e ricarica la pagina, il Dock la rimostra).

### 01/12/2026 sera, serie `s2` (a caldo, mediane di 5)

Stesso protocollo, configurazione del 29/11 (`config.py restore`), Mac libero
(World of Warcraft e Battle.net chiusi prima della serie). La build `finale` è
il codice del commit wip, ricompilato.

| Build | Modifica | Pronta (fotogrammi) | Tasto accettato |
|---|---|---|---|
| `base` | main (0.2.70), build locale | 0,801 (0,788–0,819) | 0,869 |
| `tema` | tema nel primo disegno | 0,813 (0,799–0,865) | 0,825 |
| `csp` | in più `ipc:` nella CSP | 0,816 (0,796–0,828) | 0,830 |
| `differiti` | in più dialoghi e servizi dopo il fuoco | 0,808 (0,797–0,815) | 0,870 |
| `anticipati` | in più tasti anticipati, fuoco nella vista codice | 0,801 (0,779–0,810) | 0,821 |
| `finale` | in più finestra nascosta su Mac, pulizie | 0,809 (0,799–0,815) | 0,827 |
| Note | | 1,352 (1,257–1,363) | – |
| Obsidian | | 0,819 (0,771–0,837) | – |
| app Tauri minime V0–V3 | | 0,608–0,617 | – |

Il tasto accettato si muove a passi di 50 ms (un tasto ogni 50 ms): le
differenze fra le build sono di un tasto e non contano.

Percorsi, `base` contro `finale`:

| Percorso | `base` | `finale` |
|---|---|---|
| `.md` dal Finder | 1,213 | 1,221 |
| file di codice dal Finder | 0,986, senza fuoco | 0,995, cursore nella vista codice a 0,83–0,86 |
| riapertura dal Dock dopo aver chiuso la finestra | 0,738 (finestra 0,335) | **0,282** (finestra 0,117) |
| avvio con la schermata iniziale | 1,355 | 1,339 |

Cosa dicono i numeri:

- **A caldo nessuna modifica sposta «pronta»**: tutte le build stanno fra 0,80
  e 0,82, dentro il rumore. Stasera Lettera e Obsidian sono pari (0,80 e
  0,82), Note resta a 1,35.
- **Tema:** in `base` ogni lancio ha un fotogramma bianco (0,89) prima del
  tema scuro, in `finale` nessuno. Si tiene.
- **CSP:** in `base` la prima `invoke` fallisce («Load failed») e tutto passa
  al canale di riserva; con `ipc:` nella CSP le 46–47 chiamate dell'avvio
  vanno su `ipc://` con esito 200. Non cambia «pronta», si tiene perché
  toglie l'errore e il canale lento.
- **Vista codice:** in `finale` prende il cursore, in `base` no. Si tiene.
- **Riapertura:** da 0,74 a 0,28 s, il guadagno più grande della serie.
- **App minime:** 0,61 s con la finestra di Lettera, i plugin e il menu (V3)
  come con la finestra di default (V0). Il lato nativo di Lettera costa quanto
  quello di un'app Tauri vuota; i 0,19 s in più sono tutti nella pagina.

### Tasti anticipati: non funzionavano, due cause

Nella serie i tasti premuti prima del fuoco andavano persi anche con
`anticipati` e `finale` (44–46 tasti su 60, come `base`). Con lo strumento
che registra anche gli eventi della pagina (tasti in cattura e in bolla, la
consegna di `__letteraTakeEarlyKeys`, ogni `updateState` dell'editor con lo
stack) si vede questo:

1. `boot.js` raccoglie i tasti (6–7 fra 0,43 e 0,69 s), ma a 0,68 s li
   prende e li butta `markWriteReady`. Lo chiama la schermata iniziale, che
   `App` disegna per un istante prima che arrivi la configurazione, quando
   non ci sono ancora schede anche per chi parte dal foglio bianco.
2. Verso 0,82 s, dopo che l'editor ha già preso il fuoco (0,80), il primo giro
   dell'effetto che cambia scheda azzera il foglio bianco (ramo 3d,
   `updateState` con uno stato vuoto). Cancella anche i tasti premuti nei
   primi 20–50 ms dopo il fuoco: succede anche in `main`.

Correzioni (con test che falliscono prima):

- `src/lib/main-view.ts`: prima della configurazione l'area principale resta
  vuota, niente schermata iniziale di passaggio.
- `TipTapEditor`: il primo giro non tocca una vista che mostra già il testo
  con cui è stata creata, anche se è un foglio bianco; i tasti anticipati si
  consegnano dopo quel giro, al `create` di TipTap, e solo allora si segna
  `write-ready`.

### 01/12/2026 notte, serie `s3` e `s4`: tasti anticipati riparati

`corretta` è `finale` con le correzioni dei tasti anticipati. `corretta3` è il
branch riportato su `main` (0.2.74), con in più la correzione del cursore
(sotto). A caldo, mediane di 5.

| Build | Serie | Pronta (fotogrammi) | Tasti nel documento | Primo tasto accettato |
|---|---|---|---|---|
| `base` | s3 | 0,797 | 44–45 su 60 | 0,822 |
| `finale` | s3 | 0,791 | 45–46 su 60 | 0,828 |
| `corretta` | s3 | 0,820 | 54–55 su 60 in 3 lanci, 46 in 2 | 0,387 |
| `base` | s4 | 0,821 | 45–46 su 60 | 0,814 (0,758–0,825) |
| `corretta3` | s4 | 0,817 | **53–54 su 60, sempre nell'ordine giusto** | **0,389 (0,380–0,432)** |
| Obsidian | s3 | 0,851 | – | – |

- **Si può scrivere da quando compare la finestra**: i tasti premuti da 0,38 s
  in poi (finestra a 0,39) finiscono tutti nel documento, nell'ordine giusto.
  Prima si perdevano fino a 0,81 s. I tasti premuti prima che la finestra
  esista restano persi: la pagina non c'è ancora.
- «Pronta» dei fotogrammi non cambia: il testo compare quando c'è l'editor.
- Nei due lanci falliti di `corretta` TipTap aveva già messo il cursore
  nell'editor prima della consegna, e la condizione «nessuno ha il fuoco»
  la saltava. Ora la vista che ha già il cursore prende i tasti
  (`mayTakeCaret` in `src/lib/early-keys.ts`), e il cursore entra subito, non
  al fotogramma dopo, così non si perde il tasto premuto in quei 15–30 ms.
- Stessa sessione, `base` contro `corretta3`: file di codice dal Finder 0,991
  contro 0,930, col cursore nel testo; `.md` dal Finder 1,164 contro 1,134
  (al limite del rumore). Riapertura dal Dock (s3): 0,273.

### 02/12/2026 notte, serie a freddo `s2`

Lanciata dall'utente dal suo terminale (`freddo.sh`): `sudo purge` prima di
ogni lancio, mediana di tre, stessa sessione per tutte le app.

| App | Finestra | Pronta (fotogrammi) |
|---|---|---|
| `base` (0.2.70) | 1,143 (1,064–1,210) | 1,925 (1,844–2,277) |
| `corretta3` | 1,174 (1,042–1,435) | 1,856 (1,700–2,112) |
| Note | 1,799 (1,697–1,825) | 2,163 (2,062–2,234) |
| Obsidian | 1,412 (1,215–1,493) | 1,796 (1,707–1,865) |

- Fra `base` e `corretta3` non c'è differenza: i 70 ms su «pronta» stanno
  dentro la dispersione di tre lanci. Le modifiche non peggiorano l'avvio a
  freddo.
- Il lampo bianco c'è in tutti e tre i lanci a freddo di `base` (un
  fotogramma a luminosità 0,89 fra 1,51 e 1,76 s), in nessuno di `corretta3`.
- Nella stessa sessione Lettera e Obsidian sono pari (1,86 contro 1,80, dentro
  la dispersione), Note arriva 0,3 s dopo.
- Rispetto al 29/11 pomeriggio (0.2.68 1,65, Note 2,14, Obsidian 1,63) stanotte
  Lettera e Obsidian sono più lenti di 0,15–0,25 s e Note no: a freddo la
  variazione fra sessioni è grande, e i confronti valgono solo dentro la
  stessa sessione. Il distacco da Note a freddo scende da 0,5 a 0,3 s.
- La modalità a freddo non manda tasti: il primo tasto accettato a freddo non
  è misurato.

Da fare: build e test in CI per Windows e Linux per il cambio della CSP.

### Strumento, tentativi scartati

- Libreria di misura che enumerava tutte le classi Objective-C per trovare il
  gestore IPC: +50 ms nella creazione della webview, tolta.
- System Trace di xctrace con `--launch`: registra solo una parte del lancio,
  inutile per le attese del thread principale.
- `sudo purge` non funziona dai comandi lanciati dall'assistente (niente Touch
  ID senza terminale): la serie a freddo va lanciata dal terminale
  dell'utente.

### Lato nativo, ipotesi verificate

Misurate con la libreria e risultate istantanee: `setServicesMenu`,
`setActivationPolicy`, `activateIgnoringOtherApps`. L'attesa variabile prima
di `didFinishLaunching` resta da spiegare. Per il confronto ci sono quattro
app Tauri minime con le stesse versioni (V0 finestra di default, V1 finestra
di Lettera, V2 più i plugin, V3 più il menu) in
`/Volumes/XcodeDev/dev/Lettera/lettera-tauri-minimo`, copiate in
`~/Applications/LetteraMinimo/`.
