#!/bin/sh
# Oracolo degli indirizzi: linkifyjs e `lettera-doc` cercano i link negli stessi testi casuali.
# Uso: scripts/oracolo/link.sh [seme] [testi]
set -e
cd "$(dirname "$0")/../.."
USCITA="${CARGO_TARGET_DIR:-target}/oracolo-link-${1:-1}.jsonl"
export ORACOLO_LINK_SEME="${1:-1}" ORACOLO_LINK_NUMERO="${2:-20000}" ORACOLO_LINK_USCITA="$USCITA"
npx vitest run --config scripts/oracolo/vitest.config.ts scripts/oracolo/link.run.ts > "$USCITA.log" 2>&1 || { cat "$USCITA.log"; exit 2; }
cargo run --release -q -p lettera-golden --bin oracle_doc -- link "$USCITA"
