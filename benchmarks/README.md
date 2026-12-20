# Misure di base di Lettera

Le misure della versione attuale (TypeScript su Tauri 2 e WebKit) servono da riferimento per la
nuova app nativa. Il banco che le produce sta fuori dal repo, in `~/dev/lettera-launch-bench`
(repo git locale, non di Lettera): script di lancio, `benchhook.dylib` iniettato con
`DYLD_INSERT_LIBRARIES`, documenti di prova e analisi. In questa cartella restano solo questo
file e lo storico `history.jsonl`.

Le build da misurare vanno in `~/dev/lettera-launch-bench/builds.noindex/` (la cartella
`builds` è un link, Spotlight non la indicizza) e non si installano in `/Applications`.

**Le build del banco si aggiornano da sole**, se non sono bloccate: l'aggiornamento
automatico di Lettera sostituisce la cartella dell'app con l'ultima release. È successo il
17/12/2026, quando `0.2.77.app` è diventata la 0.2.85 durante una prova. Per questo, ogni
build messa in `builds.noindex/` si blocca con `chflags -R uchg <app>`, e prima di una serie
si controlla la versione con
`/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' <app>/Contents/Info.plist`.

## Serie di base

La serie di riferimento per la riscrittura in Rust è `serie-base-0285.sh`, nel banco:
- avvio a caldo × 50;
- avvio col romanzo × 20;
- `uso.sh` × 5;
- `riposo-romanzo.sh` × 5;
- `scorri.sh` × 3.

Parte da sola quando Lettera dell'utente è chiusa e dura circa 20 minuti. Dopo si fanno due
giri di `mano-oggi.sh` con una persona alla tastiera. Le righe in `history.jsonl` con
`versione` 0.2.85 sono quelle del 20/12/2026, sullo schermo interno del MacBook Air M1
(Retina, 1680×1050 punti a 60 Hz).

## Condizioni comuni

- Mac alla corrente, sveglio e sbloccato, schermo acceso.
- Schermo principale a 60 Hz e senza risparmio energetico: con il risparmio il display link
  scende a 30 Hz e gli intervalli fra fotogrammi raddoppiano.
- Nessuna compilazione né altro lavoro pesante in corso, e le mani lontane dal Mac durante
  le prove automatiche.
- Ogni script mette da parte app e configurazione dell'utente (`utente.sh salva`) e le
  rimette all'uscita. La riconsegna aspetta che l'app dell'utente sia chiusa: con Lettera
  aperta in `/Applications` lo script resta fermo alla fine, quindi conviene chiuderla prima.
- Ogni lancio parte dalla configurazione di riferimento (`config.py restore`) e da una copia
  nuova del documento. Il primo lancio di una serie è di riscaldamento e si scarta.
- Le righe di prova (etichette tipo `prova-...`) non vanno nello storico: si controllano con
  `storico.py --dest` verso un file temporaneo.

## Avvio a caldo

```
./misura.sh <app.app> <etichetta> caldo [ripetizioni]
```

Sei lanci di fila, il primo scartato. Misura i secondi dal lancio a «finestra visibile» e a
«pronta» (contenuto uguale a quello finale), catturando la finestra con ScreenCaptureKit.
Righe in `runs/<etichetta>-caldo.jsonl`; per lo storico conta `pronta`.

## Avvio col romanzo

```
MD_FILE=$PWD/documenti/romanzo-150k.md ./misura.sh <app.app> <etichetta>-romanzo md [ripetizioni]
```

Come l'avvio a caldo, ma l'app si apre col romanzo da 150 mila parole, come col doppio clic
dal Finder. «Pronta» vuol dire che il romanzo è disegnato com'è alla fine. Nello storico la
prova si chiama `avvio-romanzo`. Da non confondere con l'«aperto» di `uso.sh`, che misura
quando l'editor ha caricato il documento e non aspetta il disegno finale.

## Uso con tasti simulati

```
./uso.sh <etichetta> <app.app> documenti/romanzo-150k.md [ripetizioni]
```

Apre il documento, porta il cursore in fondo e batte 100 tasti, uno ogni 80 ms (circa 150
parole al minuto), sintetizzati nel processo da `benchhook`. Per ogni tasto registra la
latenza dal `keydown` al fotogramma che disegna il carattere. Misura anche memoria a 7 e
17 s e CPU a riposo da 20 s. Riepilogo con `./analizza-uso.py runs/<etichetta>-uso-<documento>.jsonl`.
Nello storico la prova è `uso-tasti` e il campione è la latenza di ogni tasto, in ms.

## Latenza con tasti veri

```
./mano-oggi.sh <etichetta> [app.app] [documento.md]
```

Apre il romanzo e registra la latenza di ogni tasto che si batte a mano (si clicca nel
testo e si scrive normalmente; dopo 50 s l'app si chiude da sola). Richiede una persona
alla tastiera, quindi non rientra nelle serie automatiche. Nello storico la prova è `mano`
e il campione è sempre la latenza del tasto, in ms.

## Memoria a riposo col romanzo

```
./riposo-romanzo.sh <etichetta> <app.app> [ripetizioni]     # cinque ripetizioni di default
```

Apre `documenti/romanzo-150k.md` (150 mila parole) senza nessun input. A 30 s dal lancio
prende, come `uso.sh`, la memoria (impronta fisica, colonna MEM di `top`) dell'app e dei
processi WebKit nati col suo lancio: WebContent, GPU e rete. Righe in
`runs/<etichetta>-riposo-romanzo.jsonl`, riepilogo con la mediana del totale. Nello storico
la prova è `memoria-riposo`, il campione è il totale di ogni lancio, in MB.

## Scorrimento del romanzo

```
./scorri.sh <etichetta> <app.app> [ripetizioni]             # tre ripetizioni di default
```

Apre il romanzo, aspetta 2 s dopo che l'editor è pronto, poi scorre a 3000 px/s verso il
basso per 15 s (circa 45 mila px). Gli eventi sono di rotella in pixel con le fasi di un
trackpad, creati da `benchhook` con `CGEventCreateScrollWheelEvent`, convertiti in
`NSEvent` e consegnati con `[finestra sendEvent:]` sopra l'editor, uno ogni 8 ms. Nella
pagina si registra l'intervallo fra due callback successive di `requestAnimationFrame`, con
lo `scrollTop` di ognuna; a fine prova `scrollInfo` dice di quanti pixel è scorso il
contenitore, per accorgersi se l'input non arriva. Il riepilogo riporta i fotogrammi, i px
scorsi, mediana, p95 e massimo dell'intervallo e quanti fotogrammi superano 16,7, 20 e
33 ms.

L'intervallo che WebKit passa a `requestAnimationFrame` ha risoluzione di 1 ms, quindi a
60 Hz alterna 16 e 17 ms: «oltre 16,7 ms» conta anche i fotogrammi regolari da 17 ms.
I fotogrammi saltati davvero si leggono nelle colonne oltre 20 e oltre 33 ms.

Se in futuro gli eventi sintetici smettessero di scorrere la vista, `SCROLL_MODE=view`
chiama `scrollWheel:` direttamente sulla `WKWebView`, e `SCROLL_MODE=js` cambia lo
`scrollTop` da JavaScript. Quest'ultimo misura un'altra cosa (niente input nativo,
niente fasi di trackpad) e va indicato accanto ai numeri. Le serie di riferimento usano la
modalità predefinita (`window`).

## Storico delle misure

```
./storico.py <prova> <file.jsonl> [--versione 0.2.77] [--dest <history.jsonl>]
```

Aggiunge, senza mai riscrivere, una riga a `benchmarks/history.jsonl` di questo repo
(predefinito `/Volumes/XcodeDev/dev/Lettera/lettera/benchmarks/history.jsonl`). Prove
riconosciute: `avvio`, `avvio-romanzo`, `uso-tasti`, `mano`, `memoria-riposo`, `scorri`. Una riga per serie:

```
{"prova": "scorri", "versione": "0.2.77", "data": "2026-12-17T17:38:05+01:00",
 "macchina": "MacBookAir10,1", "alimentazione": "AC", "schermo": "1920x1080 @ 60 Hz",
 "mediana": 17.0, "p95": 17, "massimo": 23, "unita": "ms", "n": 900}
```

- `versione`: da `--versione` o dal nome del file (`0.2.77-scorri-...`); altrimenti `null`.
- `data`: data di modifica del file di misure, in ISO 8601.
- `macchina`: `sysctl -n hw.model`. `alimentazione`: `AC` o `batteria` (da `pmset -g batt`).
- `schermo`: risoluzione e frequenza dello schermo principale (`system_profiler`).
- `mediana`, `p95`, `massimo` e `unita` riguardano tutti i campioni della serie
  (secondi, millisecondi o MB a seconda della prova); `n` è il numero di campioni.
