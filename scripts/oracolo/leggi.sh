#!/bin/sh
# L'oracolo della lettura del Markdown fino all'HTML: `marked.parse` con le estensioni di Lettera
# (un processo vitest per lotto, `scripts/oracolo/leggi.run.ts`) contro
# `lettera_formats::markdown::to_unsanitized_html`, byte per byte.
# Senza argomenti: seme 1, 10000 documenti per ciascuno dei tre generatori. Esempi:
#   scripts/oracolo/leggi.sh --seme 2 --seme 3 --documenti 10000
#   scripts/oracolo/leggi.sh --seme 1 --documenti 300 --riduci 3          # riduce le prime 3 differenze
#   scripts/oracolo/leggi.sh --cartella tests/golden                      # ogni .md di una cartella
#   scripts/oracolo/leggi.sh --json test/specs/commonmark/commonmark.0.31.2.json   # campo "markdown"
#   scripts/oracolo/leggi.sh --seme 7 --documenti 60 --generatore speciali --generatore scrivi \
#       --generatore frammenti --generatore righe --fixture crates/lettera-formats/tests/dati/oracolo-leggi.json
#   scripts/oracolo/leggi.sh --cartella tests/golden --fixture crates/lettera-formats/tests/dati/oracolo-leggi-golden.json
# Esce con 0 se non ci sono differenze. Le opzioni sono in crates/lettera-golden/src/bin/oracolo_leggi.rs.
set -eu
cd "$(dirname "$0")/../.."
exec cargo run --release -q -p lettera-golden --bin oracolo_leggi -- "$@"
