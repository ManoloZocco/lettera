#!/bin/sh
# L'oracolo della lettura del Markdown fino all'HTML: `marked.parse` con le estensioni di Lettera
# (un processo vitest per lotto, `scripts/oracolo/leggi.run.ts`) contro
# `lettera_formats::markdown::to_unsanitized_html`, byte per byte.
# Senza argomenti: seme 1, 10000 documenti per ciascuno dei tre generatori. Esempi:
#   scripts/oracolo/leggi.sh --seed 2 --seed 3 --documents 10000
#   scripts/oracolo/leggi.sh --seed 1 --documents 300 --reduce 3          # riduce le prime 3 differenze
#   scripts/oracolo/leggi.sh --dir tests/golden                      # ogni .md di una cartella
#   scripts/oracolo/leggi.sh --json test/specs/commonmark/commonmark.0.31.2.json   # campo "markdown"
#   scripts/oracolo/leggi.sh --seed 7 --documents 60 --generator special --generator write \
#       --generator fragments --generator lines --fixture crates/lettera-formats/tests/data/oracle-read.json
#   scripts/oracolo/leggi.sh --dir tests/golden --fixture crates/lettera-formats/tests/data/oracle-read-golden.json
# Esce con 0 se non ci sono differenze. Le opzioni sono in crates/lettera-golden/src/bin/oracle_read.rs.
set -eu
cd "$(dirname "$0")/../.."
exec cargo run --release -q -p lettera-golden --bin oracle_read -- "$@"
