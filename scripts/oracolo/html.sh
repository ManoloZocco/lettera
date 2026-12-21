#!/bin/sh
# The oracle for HTML to document: the app's TypeScript (`markdownToRichTab`, `sanitizeStoredHtml`,
# ProseMirror's `DOMParser`; `scripts/oracolo/html.entry.ts`) in the system WebKit, the engine of the
# app, against `lettera_formats::html`. Only on macOS. It compares the document for md, html and
# saved, the sanitized HTML for sanitize.
# With no arguments: seed 1, 10000 documents per generator, for the md, html, saved kinds.
#   scripts/oracolo/html.sh --seed 2 --seed 3 --documents 10000
#   scripts/oracolo/html.sh --kind sanitize --reduce 3                     # sanitizing only, shrink 3 differences
#   scripts/oracolo/html.sh --kind html --payload /path/attacks.json       # JSON array of HTML strings
#   scripts/oracolo/html.sh --kind md --dir tests/golden                   # every .md of a folder
#   scripts/oracolo/html.sh --tables                                       # rewrite generated.rs (bun run html:tables)
# Exits with 0 if there are no differences. The options are in crates/lettera-golden/src/bin/oracle_html.rs.
set -eu
cd "$(dirname "$0")/../.."
out=target/oracolo-html
mkdir -p "$out"
if [ ! -x "$out/webkit" ] || [ scripts/oracolo/webkit.swift -nt "$out/webkit" ]; then
  swiftc -O scripts/oracolo/webkit.swift -o "$out/webkit"
fi
if [ ! -f "$out/page/index.html" ] || [ -n "$(find src scripts/oracolo package.json -newer "$out/page/index.html" -type f | head -1)" ]; then
  node_modules/.bin/vite build -c scripts/oracolo/html.vite.config.ts
  echo '<!doctype html><meta charset="utf-8"><script src="oracle.js"></script>' > "$out/page/index.html"
fi
if [ "${1:-}" = --tables ]; then
  exec "$out/webkit" "$out/page" generatedTables "$out/page/index.html" crates/lettera-formats/src/html/generated.rs
fi
exec cargo run --release -q -p lettera-golden --bin oracle_html -- "$@"
