<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/hero-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/hero-light.webp" alt="Lettera. Scrivi libri, tesi e articoli. Senza pagare tre app. Un editor Markdown gratuito per macOS, Windows e Linux. La finestra di Lettera: sul foglio bianco si scrive una lettera, «Cara scrittrice, caro scrittore, qui c'è solo la pagina. Il resto ti aspetta al bordo.»">
</picture>

**Lettera è un editor Markdown per macOS, Windows e Linux** che mette in un'app sola le modalità di concentrazione di iA Writer, la compilazione dei capitoli di Scrivener e un Thesaurus che ti dà i sinonimi già nella forma della frase. Con le app a pagamento del [confronto](https://manolozocco.github.io/lettera/#confronto), su un Mac, il primo anno si spendono più di 260 €; Lettera è gratis e lo resterà, con licenza GPL 3 e senza account, e i tuoi testi restano file Markdown sul tuo computer.

**[Scarica Lettera](https://manolozocco.github.io/lettera/#scarica)** · [Provala nel browser](https://manolozocco.github.io/lettera/prova/) · [Tutte le versioni](https://github.com/ManoloZocco/lettera/releases)

[English](README.md) · **Italiano**

- **Sinonimi già nella forma giusta.** Per «cantavamo» il Thesaurus propone «canticchiavamo», già coniugato, invece di un elenco di infiniti da adattare; in inglese, per «crawled» propone «crept». Tiene conto di tempo, persona, genere e numero, in italiano e in inglese, e funziona senza connessione. Non ho trovato un altro editor che lo faccia.
- **Un libro da una cartella di capitoli.** Come in Scrivener, scegli quali capitoli entrano e in che ordine, e Compila li unisce in un solo file Word, OpenDocument o PDF, con le note numerate di seguito. Scrivener costa 69,99 € per ogni sistema e su Linux non c'è.
- **File Word da non sistemare a mano.** Lettera scrive i `.docx` e gli `.odt` da sola, senza altri programmi da installare: note a piè di pagina vere, immagini con la didascalia, intestazioni delle tabelle ripetute a ogni pagina.
- **Il Focus sulla frase, o solo sui dialoghi.** Focus sulla frase, sul paragrafo o sulla riga, Macchina da scrivere e Senza distrazioni, come in iA Writer. Il Focus sui dialoghi lascia accese soltanto le battute, così la scena la rileggi come un copione.
- **Le formule copiate da ChatGPT si compongono appena le incolli**, anche quando hanno perso i simboli del dollaro, e poche righe di Mermaid diventano un diagramma.
- **File Markdown nelle tue cartelle.** Sulla pagina vedi titoli e grassetto al posto dei simboli; sul disco ogni documento resta un file `.md` che qualunque programma apre. Nel vault, la cartella che scegli per i tuoi testi, ogni documento tiene anche le versioni dell'ultimo mese, da confrontare e ripristinare.
- **Leggera, e si apre subito.** 18 MB da scaricare sul Mac, 16 su Windows, e pronta per scrivere in 0,85 secondi su un MacBook Air M1, prima di Note.[^avvio] Niente account e niente statistiche d'uso.

[^avvio]: Misurato il 29 novembre 2026 su un MacBook Air M1 con 8 GB di memoria e macOS 27.2, con Lettera 0.2.68: il tempo dal lancio dell'app a quando la sua finestra smette di cambiare. È la mediana di cinque avvii consecutivi, e di tre dopo aver svuotato la cache con `sudo purge`. Lettera partiva dal foglio bianco, Note dall'ultima nota aperta.

## Sinonimi che stanno nella frase

Selezioni una parola e apri il Thesaurus: risale alla parola base, da «cantavamo» a «cantare», trova i sinonimi, divisi per significato, e ti restituisce ognuno nella forma della parola che avevi scelto. La sostituzione tiene maiuscole e grassetto, e un solo annulla riporta la parola di prima.

I dizionari sono dentro l'app: circa 27.700 voci italiane dal Wikizionario, con le forme flesse di Morph-it!, e 98.700 inglesi da Open English WordNet.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/thesaurus-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/thesaurus-light.webp" alt="La frase «Da bambini cantavamo in macchina, a ogni viaggio.»: la parola «cantavamo» è selezionata, il Thesaurus si apre con i sinonimi già coniugati e «canticchiavamo» prende il suo posto.">
</picture>

## Da una cartella di capitoli al manoscritto

Un progetto è una cartella di capitoli. Li metti in ordine, scegli quali entrano e che cosa li separa, e Compila li unisce in un manoscritto, come in Scrivener: Word, OpenDocument o PDF, con le note numerate di seguito. Carattere, margini e numeri di pagina valgono solo per il manoscritto, e i capitoli restano come sono.

Anche un documento da solo si esporta in Word o in OpenDocument, in stile Classico o Moderno, oppure lo stampi o lo salvi in PDF così com'è nell'editor, formule e diagrammi compresi.

Se scrivi nel vault, ogni capitolo tiene la sua cronologia: le versioni dell'ultimo mese, da confrontare con il testo di adesso e da ripristinare senza perdere quello che c'era.

Se manca la corrente mentre salvi, il capitolo resta quello di prima, perché Lettera scrive la versione nuova in un file accanto e poi, in un colpo solo, la mette al posto della vecchia. E quando Dropbox, iCloud, Git o un altro programma cambiano un file che hai aperto, Lettera lo ricarica; se avevi modifiche tue, ti chiede quale versione tenere.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/history-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/history-light.webp" alt="I capitoli del progetto «Il tram delle sette» nella barra laterale, la finestra Compila con l'anteprima del manoscritto, poi la cronologia del capitolo «La fermata» con una versione precedente aperta, le righe tolte in rosso e quelle aggiunte in verde.">
</picture>

## Resta acceso solo quello che scrivi

Con il Focus resta accesa la frase su cui sei, o il paragrafo, o la riga se scrivi versi, e il resto si abbassa quanto vuoi tu. Il Focus sui dialoghi lascia accese soltanto le battute e spegne l'inciso del narratore; riconosce virgolette e lineette di sei lingue. La Macchina da scrivere tiene ferma la riga, come il rullo, e Senza distrazioni toglie barre e menu, che tornano quando porti il mouse al bordo.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/focus-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/focus-light.webp" alt="Una pagina sul Focus: prima resta accesa solo la frase «Questa è la frase su cui sono», poi tutto il suo paragrafo, la Macchina da scrivere tiene la riga a metà schermo e Senza distrazioni toglie le barre.">
</picture>

## Formule e diagrammi mentre li scrivi

Scrivi il LaTeX, e la formula si disegna. Scrivi le righe di un diagramma Mermaid, e il diagramma compare. Incolli una risposta di ChatGPT o di NotebookLM e le formule si compongono, mentre un prezzo come «5$» resta testo. Nel file restano il codice LaTeX e il codice Mermaid, leggibili da qualunque editor; ci sono anche le tabelle, le note a piè di pagina e otto tipi di riquadri.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/formulas-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/formulas-light.webp" alt="Una formula scritta in LaTeX, t uguale d fratto v, si compone premendo Invio; poi poche righe di Mermaid disegnano un diagramma: Idea, Scaletta, Bozza, Revisione.">
</picture>

## Il foglio diviso in due

Lo stesso capitolo a sinistra dall'inizio e a destra dalla fine, oppure due documenti diversi, ognuno con le sue schede: la scaletta accanto al capitolo, gli appunti accanto alla bozza.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/split-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/split-light.webp" alt="Una pagina sulla vista divisa si divide in due: a sinistra l'inizio, a destra la fine, dove si scrive una frase nuova.">
</picture>

## Tastiere registrate e suoni d'ambiente

Due tastiere meccaniche registrate dal vero, Cherry MX Brown e Cherry MX Black, con un suono per ogni tasto quando scende e quando risale. E sette canali da mescolare: pioggia, temporale, caminetto, ruscello, onde, caffè e rumore. Il mix lo salvi con un nome, «Notte di pioggia», e domani lo ritrovi. Ogni registrazione si scarica la prima volta che la accendi, e da lì suona anche senza rete.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/ambient-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/ambient-light.webp" alt="Il mixer dei suoni ambientali si apre dalla barra di stato accanto a una pagina sui suoni: pioggia, caminetto e caffè si accendono con i loro volumi, e il mix si salva come «Notte di pioggia».">
</picture>

## Ogni giorno un po'

Un obiettivo di parole per la giornata, con una barretta che si riempie mentre scrivi, la serie dei giorni consecutivi e la mappa dell'ultimo mese nella barra laterale, e il Pomodoro nella barra di stato.

In basso, mentre scrivi, ci sono le parole, le battute (i caratteri spazi compresi, quelli che chiedono redazioni e concorsi) e i minuti di lettura. Se selezioni un passaggio, contano solo quello.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/goals-dark.webp">
  <img src="https://raw.githubusercontent.com/ManoloZocco/lettera/main/.github/readme/it/goals-light.webp" alt="Una pagina sugli obiettivi, con le statistiche nella barra laterale: le parole di oggi e la serie. Il Pomodoro parte dalla barra di stato, poi una frase nuova porta le parole oltre l'obiettivo di 500 e la barretta diventa verde.">
</picture>

## Qualunque file di testo, con un doppio clic

Uno script Python o Rust, un `.txt`, un log, un `.csv`, un `.json`, un `.env`: Lettera li apre tutti, ognuno nel posto giusto. Il Markdown va nell'editor, con i titoli e il grassetto già sulla pagina. Testo e codice vanno nella vista per il codice così come sono sul disco, con i numeri di riga, la sintassi colorata per diciannove linguaggi, il cerca e sostituisci con le espressioni regolari e più cursori insieme. A capo e codifica restano quelli di prima, anche se il file viene da Windows, e quando salvi il file cambia solo dove l'hai toccato. Un `.rtf`, un `.docx` o un `.odt` diventa una scheda Markdown nuova, con la formattazione e le immagini, e l'originale non viene mai sovrascritto.

<details>
<summary>Scegliere Lettera come app predefinita per un tipo di file</summary>

- macOS: seleziona il file e apri *Archivio › Ottieni informazioni*, in *Apri con* scegli Lettera, fai clic su *Modifica tutto…* e conferma.
- Windows: fai clic con il tasto destro sul file, poi su *Apri con › Scegli un'altra app*, seleziona Lettera e scegli di usarla sempre.
- Linux, con il `.deb` o l'`.rpm`: fai clic con il tasto destro sul file, poi su *Apri con…*, scegli Lettera e impostala come predefinita per quel tipo di file. L'AppImage non si installa nel sistema, quindi il file manager non la conosce.

</details>

<details>
<summary>Le estensioni che Lettera riconosce</summary>

- Markdown: `.md` `.markdown` `.mdx` `.mdown` `.mkd`
- Testo e dati: `.txt` `.text` `.log` `.csv` `.tsv` `.json` `.jsonc` `.yaml` `.yml` `.toml` `.xml` `.svg` `.plist`
- Configurazione: `.ini` `.conf` `.cfg` `.env` `.properties`
- Script: `.sh` `.bash` `.zsh` `.fish` `.bat` `.cmd` `.ps1`
- Codice: `.py` `.rs` `.go` `.c` `.h` `.cpp` `.cc` `.cxx` `.hpp` `.hh` `.java` `.kt` `.swift` `.js` `.mjs` `.cjs` `.jsx` `.ts` `.tsx` `.php` `.rb` `.lua` `.r` `.pl` `.sql`
- Web: `.html` `.htm` `.css` `.scss` `.less`
- Documenti da convertire: `.rtf` `.docx` `.odt`

</details>

## Temi, caratteri e tastiera

Nove temi, fra cui Seppia, Nord e due ad alto contrasto, e quello scuro può accendersi da solo fra due orari che scegli; quattro caratteri inclusi, dal serif da libro Literata a Special Elite, che sembra battuto a macchina, oppure qualunque carattere del tuo computer; colonna da 55, 65 o 80 caratteri e rientro della prima riga, come nei romanzi. Ogni comando è nella palette dei comandi, ogni scorciatoia si cambia con un clic, e albero dei file, schede e pannelli si usano anche solo dalla tastiera e con lo screen reader.

Sulla [pagina di Lettera](https://manolozocco.github.io/lettera/#funzioni) ci sono tutte le funzioni, divise per argomento, e la finestra vera da provare.

## Installare

| Sistema | Serve | File da scaricare |
| --- | --- | --- |
| macOS | 13.3 Ventura o più recente, chip Apple o Intel | `_aarch64.dmg` per il chip Apple, `_x64.dmg` per Intel |
| Windows | 10 (versione 1803 o successiva) o 11, 64 bit | `_x64-setup.exe` |
| Linux | 64 bit: Ubuntu 24.04, Debian 13, Fedora 40 o successivi | `.AppImage`, `.deb` o `.rpm` |

I file sono nell'[ultima versione](https://github.com/ManoloZocco/lettera/releases/latest). Lettera non passa da un app store e non ha il certificato a pagamento di Apple e Microsoft, quindi la prima volta macOS e Windows chiedono una conferma in più:

- macOS 15 e successivi: apri Lettera dalla cartella Applicazioni e, al messaggio «Lettera non è stata aperta», fai clic su *Fine*. Poi in *Impostazioni di Sistema › Privacy e sicurezza* fai clic su *Apri comunque*, e alla domanda «Vuoi aprire Lettera?» di nuovo su *Apri comunque* (non su *Sposta nel Cestino*, il pulsante blu), confermando con Touch ID o con la password. Su macOS 14 e precedenti basta fare clic con il tasto destro su Lettera, scegliere *Apri* e confermare.
- Windows: se il browser dice che il file non viene scaricato spesso, scegli di tenerlo. Alla finestra blu «PC protetto da Windows» fai clic su *Ulteriori informazioni* e poi su *Esegui comunque*.

La [pagina di download](https://manolozocco.github.io/lettera/#primo-avvio) mostra ogni passaggio con i messaggi che vedrai. Da lì in poi Lettera si aggiorna da sola.

<details>
<summary>macOS dal Terminale</summary>

Nonostante il nome, lo script va bene anche sui Mac Intel: scarica il `.dmg` adatto al tuo Mac, copia Lettera nella cartella Applicazioni, le toglie l'etichetta di quarantena e la apre, senza l'avviso di macOS. Non installa nient'altro e non cambia le impostazioni di sicurezza del Mac.

```bash
curl -fsSL https://github.com/ManoloZocco/lettera/releases/latest/download/install-macos-aarch64.sh | bash
```

Per una versione precisa, anche una pre-release, scarica lo script e passagli il tag:

```bash
curl -fsSL -o install.sh https://github.com/ManoloZocco/lettera/releases/latest/download/install-macos-aarch64.sh
bash install.sh --tag v0.2.67
rm install.sh
```

Con un account amministratore lo script non chiede la password; con un account standard installa Lettera nella cartella Applicazioni dell'utente (`~/Applications`).

</details>

<details>
<summary>Linux dal terminale</summary>

```bash
cd "$(xdg-user-dir DOWNLOAD)"

# AppImage: un file solo, senza installare nulla
chmod +x Lettera_*_amd64.AppImage
./Lettera_*_amd64.AppImage

# .deb, per Debian, Ubuntu e derivate
sudo apt install ./Lettera_*_amd64.deb

# .rpm, per Fedora e derivate (su openSUSE: sudo zypper install)
sudo dnf install ./Lettera-*.x86_64.rpm
```

Con `.deb` e `.rpm` gli aggiornamenti chiedono la password.

</details>

## Compilare dal codice

Servono [Bun](https://bun.sh), [Rust](https://rustup.rs) stabile e le dipendenze di sistema di Tauri 2 ([elenco per sistema](https://v2.tauri.app/start/prerequisites/)). Su Ubuntu e Debian, la stessa lista che usa il workflow di rilascio:

```bash
sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libssl-dev patchelf file build-essential
```

Poi:

```bash
git clone https://github.com/ManoloZocco/lettera.git
cd lettera
bun install
bun tauri dev        # avvia l'app in modalità sviluppo
bun run test         # test del frontend
cargo test --manifest-path src-tauri/Cargo.toml   # test del backend Rust
```

Per creare gli installer senza la chiave con cui sono firmati gli aggiornamenti ufficiali:

```bash
bun tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

I file finiscono in `target/release/bundle/`. Una copia compilata così cerca comunque gli aggiornamenti ufficiali e, alla prima versione nuova, li installa al posto della tua. Le release le costruisce GitHub Actions a ogni push su `main`: [docs/RELEASING.md](docs/RELEASING.md).

## Segnalare un problema

Apri una [issue](https://github.com/ManoloZocco/lettera/issues) con la versione (Impostazioni › Informazioni), il sistema operativo e i passi per riprodurre il problema. Una vulnerabilità di sicurezza, invece, va segnalata in privato: [SECURITY.md](SECURITY.md).

## Licenza e ringraziamenti

Copyright © 2026 Manolo Zocco.

Lettera è software libero: puoi ridistribuirlo e modificarlo secondo i termini della GNU General Public License pubblicata dalla Free Software Foundation, versione 3 o (a tua scelta) qualsiasi versione successiva. È distribuito senza alcuna garanzia. Il testo completo è nel file [LICENSE](LICENSE). Il motore dei documenti, in `crates/lettera-model` e `crates/lettera-formats`, si può riusare anche con licenza MIT o Apache 2.0, a scelta.

Lettera si regge sul lavoro di altri, che ringrazio. I dati e le risorse che l'app include o scarica restano sotto le loro licenze:

- Thesaurus: i sinonimi italiani del Wikizionario (CC BY-SA 4.0) e del thesaurus italiano di LibreOffice, curato da LibreItalia (GPL 3); le forme flesse di Morph-it! di Marco Baroni ed Eros Zanchetta (CC BY-SA 2.0); i sinonimi inglesi di Open English WordNet (CC BY 4.0), basato su Princeton WordNet; l'ordinamento secondo le frequenze di wordfreq di Robyn Speer. Dettagli in [NOTICE.md](src-tauri/resources/thesaurus/NOTICE.md).
- Suoni delle tastiere: i pacchetti di [Mechvibes](https://github.com/hainguyents13/mechvibes) distribuiti da [thock-soundpacks](https://github.com/kamillobinski/thock-soundpacks) (MIT), in `public/sounds/*/CREDITS.md`.
- Suoni d'ambiente: registrazioni di [Freesound](https://freesound.org) in pubblico dominio (CC0), con i nomi degli autori in [scripts/ambient/CREDITS.md](scripts/ambient/CREDITS.md).
- Caratteri: Literata, Inter e JetBrains Mono (SIL Open Font License 1.1) e Special Elite (Apache 2.0), con le licenze accanto ai file in `public/fonts/`.
- Codice: [Tauri](https://tauri.app), [React](https://react.dev), [TipTap](https://tiptap.dev) e [ProseMirror](https://prosemirror.net), [CodeMirror](https://codemirror.net), [KaTeX](https://katex.org), [Mermaid](https://mermaid.js.org) e le altre librerie elencate in `package.json` e nei `Cargo.toml`.
