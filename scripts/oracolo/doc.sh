#!/bin/sh
# Oracolo di `lettera-doc`: l'editor di oggi fa operazioni casuali su documenti casuali, Rust le rifà, si confronta.
# Uso: scripts/oracolo/doc.sh [seme] [documenti] [doc | stato]
#  - doc: le trasformazioni del documento, fatte da ProseMirror;
#  - stato: selezione, comandi, tasti e cronologia, fatti da TipTap con le estensioni dell'app.
set -e
cd "$(dirname "$0")/../.."
QUALE="${3:-doc}"
USCITA="${CARGO_TARGET_DIR:-target}/oracolo-$QUALE-${1:-1}.jsonl"
export ORACOLO_DOC_SEME="${1:-1}" ORACOLO_DOC_NUMERO="${2:-200}" ORACOLO_DOC_USCITA="$USCITA"
npx vitest run --config scripts/oracolo/vitest.config.ts "scripts/oracolo/$QUALE.run.ts" > "$USCITA.log" 2>&1 || { cat "$USCITA.log"; exit 2; }
cargo run --release -q -p lettera-golden --bin oracle_doc -- "$QUALE" "$USCITA"
