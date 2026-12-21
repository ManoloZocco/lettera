#!/bin/sh
# L'oracolo della scrittura del Markdown su documenti generati: li converte il TypeScript di oggi
# (un processo vitest per lotto) e `lettera_formats::markdown::write`, poi confronta.
# Senza argomenti: seme 1, 10000 documenti. Esempi:
#   scripts/oracolo/md.sh --seed 2 --seed 3 --documents 10000
#   scripts/oracolo/md.sh --seed 1 --documents 300 --reduce 3     # riduce le prime 3 differenze
#   scripts/oracolo/md.sh --seed 99 --documents 150 --fixture crates/lettera-formats/tests/data/oracle-md.json
# Esce con 0 se non ci sono differenze. Le opzioni sono in crates/lettera-golden/src/bin/oracle_md.rs.
set -eu
cd "$(dirname "$0")/../.."
exec cargo run --release -q -p lettera-golden --bin oracle_md -- "$@"
