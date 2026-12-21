#!/bin/sh
# L'oracolo della scrittura del Markdown su documenti generati: li converte il TypeScript di oggi
# (un processo vitest per lotto) e `lettera_formats::markdown::scrivi`, poi confronta.
# Senza argomenti: seme 1, 10000 documenti. Esempi:
#   scripts/oracolo/md.sh --seme 2 --seme 3 --documenti 10000
#   scripts/oracolo/md.sh --seme 1 --documenti 300 --riduci 3     # riduce le prime 3 differenze
#   scripts/oracolo/md.sh --seme 99 --documenti 150 --fixture crates/lettera-formats/tests/dati/oracolo-md.json
# Esce con 0 se non ci sono differenze. Le opzioni sono in crates/lettera-golden/src/bin/oracolo_md.rs.
set -eu
cd "$(dirname "$0")/../.."
exec cargo run --release -q -p lettera-golden --bin oracolo_md -- "$@"
