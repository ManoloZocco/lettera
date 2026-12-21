# Corpus golden

I documenti di prova e, accanto, quello che l'app di oggi (la 0.2.77, TypeScript) ne fa: il JSON
TipTap dopo l'apertura e ogni formato di esportazione. La riscrittura in Rust deve produrre gli
stessi attesi, oppure cambiarli di proposito, in un commit che lo dice.

Gli attesi sono **la fotografia del comportamento di oggi, difetti compresi**: non sono la
specifica di quello che l'app dovrebbe fare. I difetti noti stanno in fondo.

## Cosa contiene

Ogni cartella `tests/golden/<nome>/` ha un `sorgente.*` (e i file che il sorgente richiama) e la
cartella `attesi/`.

| Cartella | Sorgente | Cosa prova |
| --- | --- | --- |
| `testo-italiano` | `sorgente.md` | Accenti (anche maiuscoli), caporali, virgolette alte e basse, apostrofi dritti e tipografici, puntini, trattini, intestazioni da H1 a H6, grassetto, corsivo, barrato, evidenziato, sottolineato, codice in linea, esponente e pedice, collegamenti, due note a piè di pagina (una citata due volte), variabili `{{chiave}}`, filetto, citazione, a capo forzato. Unico documento esportato anche con lo stile «moderno». |
| `tabelle` | `sorgente.md` | Tabella a pipe con allineamenti, tabella HTML con celle unite (`colspan`, `rowspan`), tabella senza intestazione. |
| `formule` | `sorgente.md` | Formule in linea e a blocco (frazioni, radici, matrici, sommatorie), anche dentro un elenco. |
| `diagramma-mermaid` | `sorgente.md` | Due diagrammi Mermaid (flusso, sequenza). |
| `immagini` | `sorgente.md` + tre PNG | Immagini relative (anche usata due volte), con titolo, larghezza, didascalia, larghezza piena; data URI PNG e SVG; file mancante; immagine remota; immagine in un elenco. |
| `liste-annidate` | `sorgente.md` | Elenchi puntati a quattro livelli, voce con due paragrafi, numerati annidati, numerazione che parte da 5, attività con spunta annidate, elenco in una citazione. |
| `frontmatter` | `sorgente.md` | Frontmatter YAML (con liste e mappe annidate) messo da parte all'apertura e rimesso al salvataggio; un `---` nel testo che non è frontmatter. |
| `codice` | `sorgente.md` | Un blocco per ciascuno dei 37 linguaggi del gruppo `common` di lowlight (`createLowlight(common)`, quello che l'editor carica in `code-highlight.ts`), più un blocco senza linguaggio. |
| `blocchi-speciali` | `sorgente.md` | Gli otto tipi di callout, colonne affiancate (`::: layout-row`), immagine segnaposto. |
| `romanzo-150k` | `sorgente.md` | Il romanzo di prova del banco di misura, 150 000 parole, copiato da `~/dev/lettera-launch-bench/documenti/romanzo-150k.md`. Il testo non è un romanzo vero: è generato. Nella copia le parole che venivano da nomi di persona sono sostituite con altre dello stesso vocabolario. |
| `da-docx`, `da-odt`, `da-rtf` | `sorgente.docx`, `.odt`, `.rtf` | Lo stesso testo inventato (`scripts/golden/office/lettera-di-prova.html`), salvato da LibreOffice nei tre formati e aperto con l'importazione dell'app. |
| `da-rtf-semplice` | `sorgente.rtf` | Un RTF scritto a mano, con le sole parole di controllo base: l'unico RTF che l'importazione sa leggere (vedi i difetti). |

## Gli attesi

Dentro `attesi/` di ogni documento:

| File | Come nasce |
| --- | --- |
| `doc.json` | Il JSON TipTap dell'editor dopo l'apertura (`editor.getJSON()`), cioè quello che l'editor riceve. Per i Markdown: `markdownToRichTab`, poi un `Editor` con `createDocumentExtensions`. Per i documenti Office: `openImportedFile`, poi lo stesso editor. |
| `doc-assestato.json` | Il JSON dopo la prima transazione dell'editor (vedi sotto), solo quando differisce da `doc.json`. È l'ingresso di tutti gli attesi che seguono. |
| `documento.md` | Il Markdown che l'app salva: `composeMarkdownFile(htmlToMarkdown(editor.getHTML()), frontmatter)`, come «Esporta Markdown». |
| `documento.html` | `exportHtml`. |
| `documento-docx/`, `documento-odt/` | `exportDocx`, `exportOdt` con lo stile «classico» e lingua italiana. Cartelle, non zip: il pacchetto scompattato e normalizzato (vedi sotto). `_pacchetto.txt` elenca le voci dello zip nell'ordine in cui compaiono. |
| `documento-moderno-docx/`, `documento-moderno-odt/` | Come sopra con lo stile «moderno» (solo per `testo-italiano`). |
| `importato.md`, `importato-immagini/` | Solo per i documenti Office: il Markdown che l'importazione produce e le immagini che salva accanto al file. |

Il titolo del documento, nei metadati dell'esportazione, è il nome della cartella.

**L'editor assestato.** Nell'app, all'apertura il documento prende il focus, e quella è la prima
transazione dell'editor. Alla prima transazione `TrailingNode` (nello StarterKit di TipTap)
aggiunge un paragrafo vuoto in fondo se l'ultimo blocco non è un paragrafo: un blocco di codice,
una lista, un'immagine, le note. Il paragrafo nuovo cambia il documento, e allora gira anche la
rinumerazione delle note (`FootnoteRenumber`). Ogni salvataggio ed esportazione dell'app vede
l'editor dopo questo passo, e così il congela: dopo `doc.json` fa una transazione vuota
(`assesta` in `scripts/golden/congela.ts`), e tutto il resto parte da lì.

**Non c'è l'esportazione PDF.** «Esporta PDF» e «Stampa» passano dalla stampa nativa della
WebView (`print_page`): non si può chiamare fuori dall'app. Ci sono scenari WebView per quello.
Non c'è nemmeno l'esportazione del progetto compilato (`exportCompiledDocument`), che ha bisogno di
un progetto con il suo indice.

## Come si rigenera

```sh
bun run golden:congela
```

È `vitest run --config scripts/golden/vitest.config.ts`: stesso ambiente dei test dell'app
(jsdom), ma lancia solo `scripts/golden/congela.run.ts`: si chiama `.run.ts` e non `.test.ts`,
così `bun run test` non lo esegue, perché riscrive gli attesi. Si può limitare a un documento con `-t <nome>`. Dura circa trenta secondi, il
romanzo compreso.

`scripts/golden/congela.ts` non contiene codice di conversione: ogni passo è una funzione
dell'app. Gli unici pezzi finti stanno in `scripts/golden/finti.ts` e sono i comandi Tauri che
leggono e scrivono file, rifatti sul disco di Node dentro una cartella virtuale `/golden/<nome>/`
(così nessun percorso della macchina entra negli attesi). Per l'importazione dei DOCX,
`mammoth` è quello per il browser (`mammoth.browser.js`, lo stesso codice con cui la WebView lo
carica).

Dopo aver rigenerato, `git diff tests/golden` mostra cosa è cambiato. Due esecuzioni di fila
non devono cambiare niente: `git diff --exit-code tests/golden`.

I tre sorgenti Office (`da-docx`, `da-odt`, `da-rtf`) si creano con
`scripts/golden/office/crea-sorgenti-office.sh` (LibreOffice). Si lancia di rado: LibreOffice
scrive date e identificativi diversi a ogni esecuzione, quindi rigenerarli cambia anche gli
attesi.

Oltre al corpus, la scrittura del Markdown in Rust (`crates/lettera-formats`) ha un oracolo su
documenti generati: `scripts/oracolo/md.sh [--seme N]... [--documenti N]` genera documenti validi per lo schema
(`crates/lettera-golden/src/genera_md.rs`), li fa convertire in un colpo solo dal TypeScript di oggi
(`bun run oracolo:md`) e da `write`, e confronta; `--riduci K` riduce le prime differenze al caso
minimo e `--fixture FILE` rifà `crates/lettera-formats/tests/dati/oracolo-md.json`, che il test
veloce di `lettera-formats` legge senza bun.

Lo stesso schema vale per la lettura, da Markdown a HTML (`markdown::to_unsanitized_html`, il porting di
marked): `scripts/oracolo/leggi.sh` fa convertire i documenti generati (`genera_leggi.rs`), le cartelle
di `.md` (`--cartella`) e gli esempi di spec in JSON (`--json`) dal TypeScript (`bun run oracolo:leggi`,
`scripts/oracolo/leggi.run.ts`) e da Rust, e confronta l'HTML byte per byte. `--fixture FILE` rifà i
dati congelati `oracolo-leggi.json` e `oracolo-leggi-golden.json` (HTML dei `.md` di questo corpus), che il
test `crates/lettera-formats/tests/read.rs` legge senza bun. Le regole di marked si rigenerano con
`bun run marked:regole`.

## Cosa normalizza `scripts/golden/normalizza.ts`

Due esportazioni dello stesso documento non sono uguali byte per byte. Per i pacchetti zip
(DOCX, ODT) la normalizzazione fa solo questo:

1. scompatta lo zip e ne elenca le voci nell'ordine in cui compaiono (`_pacchetto.txt`): nell'ODT
   `mimetype` deve essere la prima;
2. riscrive le parti XML (`.xml`, `.rels`) con un nodo per riga, senza rientri, con gli attributi
   in ordine alfabetico (le dichiarazioni `xmlns` comprese), a capo e tabulazioni del testo come
   riferimenti numerici;
3. toglie gli spazi fra i tag: i nodi di solo spazio che contengono un a capo, dentro un elemento
   che ha altri elementi. Gli spazi senza a capo restano;
4. sostituisce con `[data]` il contenuto degli elementi `dc:date`, `dcterms:created`,
   `dcterms:modified`, `cp:lastPrinted`, `meta:creation-date`, `meta:date`, `meta:print-date` e
   il valore dell'attributo `w:date` (costanti `ELEMENTI_DATA` e `ATTRIBUTI_DATA`);
5. rinomina gli identificativi di relazione casuali (`rId` più 21 caratteri a caso: la libreria
   `docx` li dà ai collegamenti) in `rId-casuale-N`, con N nell'ordine in cui compaiono nel
   pacchetto, uguale fra le parti che li dichiarano e le parti che li usano;
6. lascia com'è tutto il resto, compresi i file binari (le immagini).

Non normalizza testo, stili, struttura, ordine degli elementi, né l'ordine delle voci dello zip.
Non conserva la dichiarazione `<?xml …?>` (il parser non la espone), né le date e il metodo di
compressione delle singole voci dello zip.

L'esportazione HTML, il Markdown e il JSON non hanno niente da normalizzare.

## Difetti dell'app di oggi che gli attesi fotografano

Trovati compilando il corpus; sono nei file attesi com'è oggi. Se un giorno si correggono, gli
attesi cambiano con la correzione.

- **RTF.** La libreria di importazione (`@jonahschulte/rtf-toolkit`) non legge l'RTF di
  LibreOffice: ne esce un solo paragrafo con i nomi dei caratteri (`da-rtf/attesi/importato.md`),
  senza il testo del documento. Legge solo un RTF semplice (`da-rtf-semplice`), e anche lì perde
  il centrato e le voci dell'elenco puntato diventano paragrafi.
- **Tabelle importate.** L'importazione di DOCX e ODT non ha una regola per le tabelle: le celle
  diventano paragrafi in fila (`da-docx/attesi/importato.md`).
- **ODT importato.** Gli elenchi numerati diventano puntati, e il barrato si perde.
- **DOCX importato.** Sottolineato, apice e pedice si perdono.
- **Celle unite.** Il JSON le tiene (`colspan`, `rowspan`), ma «Esporta Markdown» scrive una tabella
  a pipe che le appiattisce (`tabelle/attesi/documento.md`).
- **Variabili.** Fuori da un progetto, le variabili `{{chiave}}` restano com'è nell'esportazione
  Word e OpenDocument.
