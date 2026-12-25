# AGENTS.md

Istruzioni per gli agenti che lavorano su Lettera, in particolare sul codice Rust della
riscrittura nativa. Valgono insieme alle regole del progetto in `CLAUDE.md`.

Lettera è un editor di scrittura. Oggi è un'app Tauri 2 con l'interfaccia in React e
TipTap. È in corso una migrazione graduale a Rust nativo (GPUI), nell'ordine seguente:
1. la logica passa dentro l'app di oggi, crate per crate;
2. una shell nativa sostituisce la WebView, ma solo quando la matrice di parità è chiusa.

## Mappa

| Percorso | Cosa contiene |
| --- | --- |
| `Cargo.toml` | Workspace senza `[package]`. La versione dell'app sta in `src-tauri/Cargo.toml` e la riscrive la CI: non toccarla a mano. |
| `src-tauri/` | Il backend Tauri dell'app di oggi (pacchetto `lettera`). |
| `crates/sync-core/` | Sincronizzazione CRDT (automerge, iroh), senza Tauri. La usano l'app di oggi (`src-tauri/src/sync/`, `src/hooks/useVaultSync.ts`) e la nativa (`crates/lettera-desktop/src/sync.rs`). |
| `crates/lettera-model/` | Modello del documento (albero ProseMirror, schema, JSON di TipTap senza perdite), senza I/O. Lo schema in `src/schema_generated.rs` si rigenera con `bun run modello:schema`. |
| `crates/lettera-golden/` | Crate di sviluppo (non va nell'app): normalizzazione dei pacchetti DOCX/ODT portata 1:1 da `scripts/golden/normalizza.ts` e il comando `compare <sorgente> <operazione>`, che lancia l'oracolo TS e la strada Rust e mostra la prima differenza. Le operazioni sono l'elenco `OPERATIONS` in `src/compare.rs`. I pacchetti grezzi dei test stanno in `tests/data/` e si rigenerano con `bun run oracolo:zip`. |
| `crates/lettera-formats/` | Formati di file dal modello del documento, senza I/O. Oggi il Markdown in scrittura (`markdown::write`) e in lettura (`markdown::read`) e l'HTML in lettura (`html::to_document`), con gli stessi risultati dell'app. L'RTF in scrittura (`rtf::write`) serve agli appunti dell'editor nativo. L'RTF in lettura (`rtf::read`) corregge invece i difetti dell'importazione di oggi, e lo stesso fanno l'ODT e il DOCX in lettura (`odt::read`, `docx::read`). Ciò che i lettori di RTF, ODT e DOCX hanno in comune sta in `src/import/`. L'ODT in scrittura (`odt::write`) e il DOCX in scrittura (`docx::write`) danno lo stesso XML di oggi; ciò che hanno in comune sta in `src/export/` (oracoli: `oracle_odt`, `oracle_docx`). Le parti del DOCX che non cambiano mai stanno in `src/docx/fixed/`, come le scrive la libreria `docx`. I generatori di documenti casuali e gli oracoli stanno in `crates/lettera-golden` (`scripts/oracolo/{md,leggi,html}.sh`); quello dell'HTML interroga il WebKit di sistema e gira solo su macOS. |
| `crates/lettera-doc/` | La modifica del documento, senza I/O: albero immutabile condiviso, posizioni (unità UTF-16 come ProseMirror), passi annullabili, trasformazioni, selezione, stato, cronologia, tabelle, comandi (`commands`) e tasti (`commands::keys`). `Editor` tiene insieme tutto: ciò che si scrive, le scorciatoie Markdown e la tipografia (`src/typing.rs`), le correzioni automatiche dopo ogni modifica (`src/settle.rs`), gli indirizzi che diventano link (`src/linkify.rs`, `src/autolink.rs`; l'elenco dei domini si rigenera con `bun run modello:tld`) e ciò che diventa un testo incollato (`src/paste.rs`, `src/latex.rs`). `Editor::plain` modifica invece un testo semplice, una riga per paragrafo e senza conversioni (`src/plain.rs`): file di codice e campi di testo. È ProseMirror con i comandi di TipTap portato in Rust (licenze in `THIRD-PARTY-LICENSES.md`). Oracolo: `scripts/oracolo/doc.sh [seme] [documenti] [doc\|stato]` (`doc`: le trasformazioni, con gli stessi passi di ProseMirror; `stato`: comandi, tasti e cronologia dell'editor vero), che fa fare operazioni casuali all'editor di oggi e le rifà con `oracle_doc` (`src/{doc,state}_oracle.rs` in `lettera-golden`); `scripts/oracolo/link.sh` confronta gli indirizzi e le formule senza dollari trovati nei testi. |
| `crates/lettera-lang/` | Parole, caratteri, tempo di lettura, frequenza delle parole, lingua del testo, statistiche e sessione di scrittura, dialoghi e frase con il cursore (per le modalità che attenuano il resto), parola da cercare nel thesaurus, senza I/O né orologio (la data di oggi e l'istante sono parametri). Stessi risultati dell'app, difetti compresi (tranne la lingua, che usa `whatlang`); oracolo: `oracle_lang` in `crates/lettera-golden` (`bun run oracolo:lang`), tempi: `measure_lang`. |
| `crates/lettera-project/` | La logica di progetto dell'app, senza I/O: backup, versioni, sessione, binder e compilazione in Markdown (`src/lib/{backup,history,session,binder,compile}.ts`), con gli stessi risultati. Date, istanti, fuso e identificativi arrivano come parametri. Oracolo: `oracle_project` in `lettera-golden`. |
| `crates/lettera-config/` | La configurazione dell'app, senza I/O: impostazioni tipizzate con versione e migrazioni, sede (app o vault), mixer ambientale, accordo fra finestre, scorciatoie e snippet letti dal file. Stessi risultati dell'app, tranne due difetti: un file illeggibile non si riscrive, e un campo storto non butta via gli altri. Oracolo: `oracle_config` in `lettera-golden` (`bun run oracolo:config`). |
| `crates/lettera-editor/` | L'editor nativo: una vista GPUI sopra `lettera-doc` (impaginazione, cursore, mouse, IME, copia e incolla, immagini caricate solo vicino allo schermo, snippet, accessibilità, Servizi di macOS). Non conosce file, schede o impostazioni. **Fuori dal workspace**, con il suo `Cargo.lock`, `rust-toolchain.toml` (1.100.0, lo chiede GPUI) e `deny.toml`: i comandi si lanciano da dentro la cartella. Prove senza schermo in `src/tests.rs`; `cargo run --release --example window -- file.md` apre un documento, e con `LETTERA_MEASURE=scroll` o `type` misura i fotogrammi (la finestra dev'essere visibile). |
| `crates/lettera-theme/` | L'aspetto dell'app, senza I/O: colori dei temi, accenti, interlinea, spazi, larghezza e caratteri. I colori stanno in `src/palettes_generated.rs` e si rigenerano con `bun run modello:temi`; i test li confrontano con `globals.css` e ne verificano il contrasto. |
| `crates/lettera-workspace/` | Su cosa lavora una finestra, senza I/O: percorsi, tipi di file e linguaggi (`files`), vault e chiavi della sincronizzazione (`vault`), riquadri con le schede e l'anteprima (`panes`), anteprima che segue il sorgente (`scroll`). |
| `crates/lettera-sound/` | I suoni, senza I/O e fino ai campioni: tasti che scattano (`typing`), mixer ambientale (`ambient`), rumori (`noise`), catalogo e decodifica dei file (`files`). Chi ha la scheda audio chiama `render`: nella nativa è `lettera-desktop/src/sound.rs`. |
| `crates/lettera-desktop/` | La shell nativa (GPUI): finestre, schede e riquadri, salvataggio, chiusura protetta, sessione, cartella, barra di stato, menu. `src/window.rs` fa, `src/ui.rs` disegna; i testi vengono da `src/locales/`. Il documento sta nella scheda (`Panes<Document>`), gli editor lo seguono. **Fuori dal workspace** come `lettera-editor`. Finché non sostituisce l'app di oggi tiene impostazioni e sessione in una cartella sua (`com.lettera.editor.native`, o `LETTERA_CONFIG`). I documenti senza file che il sistema chiude senza domande tornano al prossimo avvio (`src/recovery.rs`). La tavolozza dei comandi è in `src/palette.rs`; `cargo run --example show` apre dei file ed esegue dei comandi, per guardare la finestra senza toccare la tastiera. Scenari del gruppo C in `src/tests.rs`, con file veri e finestre senza schermo: `cd crates/lettera-desktop && cargo test`. I caratteri in `fonts/` si rigenerano con `scripts/caratteri-nativi.py`. |
| `crates/lettera-pdf/` | Il documento in PDF con Typst, nei due aspetti classico e moderno (`src/looks/*.typ`), senza I/O (caratteri e immagini li dà chi chiama), e i disegni di formule e diagrammi per lo schermo. Le formule passano da LaTeX a Typst con `tylax`, i diagrammi Mermaid da `merman`; quelli che non si possono disegnare restano scritti com'erano. **Fuori dal workspace**, con il suo `Cargo.lock`: `cd crates/lettera-pdf && cargo test`. Lo usa solo la nativa. |
| `crates/lettera-doc/` | Il documento che si modifica: albero immutabile, posizioni, passi, transazioni, selezione, annulla, comandi, testo semplice (`plain`). Porting di ProseMirror (`THIRD-PARTY-LICENSES.md`), senza I/O. Oracoli in `scripts/oracolo/`. |
| `crates/lettera-disk/` | I file sul disco, per l'app di oggi e per la nativa: scrittura intera o niente, codifiche, cartelle, ricerca nei file, backup e ripristino, cestino. È il crate che fa I/O. |
| `crates/lettera-thesaurus/` | I sinonimi di una parola, in italiano e in inglese, nella forma della parola: legge i dati di `src-tauri/resources/thesaurus` (cartella passata da chi chiama). In comune fra le due versioni. |
| `crates/lettera-cards/` | La modalità schede, senza I/O: il file di un mazzo (impostazioni nel frontmatter, `---` fra le schede, commento `<!-- card: … -->`), le misure di una scheda, la grandezza del testo che ci sta, un testo diviso in schede. Chi misura il testo passa una funzione. I mazzi di `tests/data/` li scrive l'app di oggi (`bun run oracolo:schede`). |
| `crates/lettera-spell/` | L'ortografia della nativa, senza I/O: parole sbagliate di un testo, suggerimenti, parole imparate, con `spellbook` (Hunspell in Rust). I dizionari delle sei lingue stanno in `dictionaries/`, compressi, con autori e licenze in `NOTICE.md`. |
| `crates/lettera-update/` | Gli aggiornamenti della nativa, senza I/O: legge lo stesso `latest.json` dell'app di oggi, sceglie il file del sistema, controlla la firma minisign e la versione firmata. Scaricare, installare e chiedere stanno in `lettera-desktop` (`web.rs`, `install.rs`, `update.rs`). Sono spenti finché la compilazione non ha `LETTERA_UPDATES`: oggi il manifest contiene ancora l'app Tauri. |
| `crates/lettera-workspace/` | Su che cosa lavora una finestra, senza I/O: percorsi e tipi di file, vault, riquadri e schede, anteprima accanto al sorgente. |
| `crates/lettera-theme/` | Colori dei temi, accenti e misure del testo. `src/palettes_generated.rs` si rigenera con `bun run modello:temi`. |
| `crates/lettera-editor/` | L'editor GPUI sopra `lettera-doc`: impaginazione, cursore, tastiera, accessibilità, colori della sintassi. Non conosce l'app. **Fuori dal workspace**, con il suo `Cargo.lock`, Rust 1.100 ed edition 2024; qui si usa `cargo fmt`. |
| `crates/lettera-desktop/` | L'app nativa: finestre, schede, menu, impostazioni, file. **Fuori dal workspace.** Configurazione in una cartella sua (`com.lettera.editor.native`, oppure `LETTERA_CONFIG`). Le prove della finestra stanno in `src/tests.rs`. |
| `crates/lettera-desktop/src/cards*.rs` | La modalità Card della nativa: la vista (un editor per card), il pannello delle impostazioni e l'esportazione, che impagina con `lettera_pdf::lay_out_cards`. |
| `crates/sync-peer/` | Peer di prova senza interfaccia. **Fuori dal workspace**, con il suo `Cargo.lock`. |
| `src/` | Frontend React/TipTap e logica TS, con i test vitest. |
| `specs/parity-matrix.toml` | Tutto quello che la versione nativa deve fare prima di sostituire quella di oggi. |
| `tests/golden/` | Documenti di riferimento con l'output di oggi congelato. |
| `scripts/parity/`, `scripts/golden/` | Generano e contano la matrice (`regole.ts` assegna le destinazioni per file di test); rigenerano il corpus golden. |
| `scripts/app-nuova/` | I pacchetti dell'app in Rust: `pacchetto-macos.ts <cartella>` per macOS, `pacchetto-altri.ts <cartella>` per Windows e Linux, dal sistema su cui girano. Dentro ci sono le risorse e le licenze delle librerie. Il lavoro «App nuova» della CI li costruisce, li installa e fotografa l'app aperta. |
| `scripts/oracolo/` | L'oracolo TS: l'uscita della pipeline di oggi per un documento del corpus e un'operazione (`bun run oracolo:ts`, con variabili d'ambiente; di solito lo lancia `confronta`), e i pacchetti grezzi per i test Rust (`bun run oracolo:zip`). |
| `deny.toml` | Licenze, fonti e avvisi di sicurezza ammessi (`cargo deny check`). |

## Regole del codice Rust

- **Crate puri senza I/O.** Il modello, i formati e la logica non leggono file, non aprono
  rete e non toccano l'orologio: ricevono e restituiscono dati. L'I/O sta in crate separati
  o nella shell. Così si provano con test deterministici.
- **Niente `unwrap` né `expect` nelle librerie** (il lint `clippy::unwrap_used` è attivo per
  tutto il workspace). Si restituisce un errore tipizzato. Un'eccezione va messa su una sola
  funzione, con `#[allow(clippy::unwrap_used)]` e una riga che spiega perché non può fallire.
  Nei test `unwrap` va bene.
- **Mai indebolire un test** per farlo passare: niente asserzioni tolte, soglie allargate o
  test segnati `#[ignore]` senza dirlo. Se un test sembra sbagliato, si chiede.
- **Licenze.** Ogni dipendenza nuova deve passare `cargo deny check`. Non si aggiungono licenze
  ad `allow` senza chiedere. Lettera è GPL-3.0-or-later, il motore (`lettera-model`,
  `lettera-formats`, `lettera-doc` e i crate che verranno sopra: editor) è `MIT OR Apache-2.0`: lì non
  entra codice preso da progetti GPL o LGPL, nemmeno tradotto. Chi porta codice di altri aggiunge la
  licenza in `THIRD-PARTY-LICENSES.md` del crate.
- **Il motore è in inglese** (dal 21/12/2026): nomi, commenti, documentazione, messaggi d'errore e
  nomi dei test, perché un giorno si possa pubblicare a parte. È in inglese anche
  `lettera-golden`, il crate delle prove. Restano in italiano commit, matrice di parità, documenti di prova e
  gli script in `scripts/`.
- **Il motore non conosce l'app:** nessun crate del motore dipende da Tauri, dalla shell, da schede,
  impostazioni o file su disco.
- **API pre-1.0** (GPUI e simili): si leggono nei sorgenti in `~/.cargo/registry/src/` alla
  versione del `Cargo.lock`, non a memoria. Cambiano spesso fra una versione e l'altra.
- **Prima di finire:** `cargo clippy --workspace --all-targets -- -D warnings` e
  `cargo test --workspace` (o `cargo nextest run --workspace`). Per i crate fuori dal workspace gli
  stessi comandi si lanciano dalla loro cartella, con `--locked`, insieme a `cargo deny check`. La CI usa Rust stabile
  aggiornato, che può avere lint più nuovi di quello locale.

## Matrice di parità

- Ogni funzione o correzione dell'app TS aggiunge una voce a `specs/parity-matrix.toml`
  nello stesso commit. I casi nuovi dei test vitest si aggiungono con
  `bun scripts/parity/inventario.ts`. Un comportamento che nessun test copre si scrive a mano.
- Gruppi:
  - A: logica pura;
  - B: comando dell'editor;
  - C: flusso d'interfaccia;
  - D: obsoleto, con il motivo;
  - W: cosa dava gratis la WebView;
  - S: difetto nato dalla WebView.
- Una voce si chiude (`stato = "portata"`) solo quando il comportamento è coperto da un test
  Rust o da uno scenario sulla nativa. Va scritto in `destinazione` dove sta quel test o
  quello scenario.
- `bun scripts/parity/conta.ts` deve uscire con 0.
- Un formato portato in Rust deve dare gli stessi risultati di `tests/golden/`. Si confronta
  con la normalizzazione di `scripts/golden/normalizza.ts`, portata 1:1.

## Come si lavora

- **Worktree.** Si lavora in un worktree, mai con checkout nella cartella principale: ci
  lavorano altre sessioni. rust-analyzer regge un solo worktree Rust alla volta.
- Non toccare `src-tauri/tauri.conf.json` se ha modifiche locali non tue. Non toccare `.deja/`.
- Commit in italiano, nello stile del repository. Nessuna attribuzione a Claude.
- Niente push e niente release senza il permesso dell'utente. Ogni push su `main` fa uscire una
  release.

## Brief per gli agenti

Chi affida un compito a un agente scrive un brief autosufficiente: l'agente non ha letto la
conversazione. Formato, come in `docs/plans/` (piani esecutivi delle fasi):

- **Modello:** modello ed effort, con il motivo. Si sceglie il più piccolo che regge il
  compito. Si aggiunge una revisione di un modello più forte dove un errore costa caro.
- **Leggi prima:** i file da leggere prima di scrivere.
- **Fatti verificati:** numeri di riga, nomi e comportamenti controllati sul codice, con la data.
- **Passi:** cosa fare, nell'ordine.
- **Non fare:** gli errori più probabili.
- **Fatto quando:** i comandi da lanciare e il risultato atteso.
- **Fermati e chiedi se:** quando restituire il controllo invece di improvvisare.

Più il modello è piccolo, più il brief dev'essere esplicito.
