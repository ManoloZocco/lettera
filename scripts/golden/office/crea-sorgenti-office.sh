#!/usr/bin/env bash
# Crea i tre documenti Office del corpus golden (da-docx, da-odt, da-rtf) con
# LibreOffice, a partire da lettera-di-prova.html. Si lancia a mano, di rado:
# i file prodotti si committano e congela.ts li legge come sono (LibreOffice
# scrive date e identificativi diversi a ogni esecuzione, quindi rigenerarli
# cambia i sorgenti e, di conseguenza, gli attesi).
set -euo pipefail

cd "$(dirname "$0")/../../.."
SOFFICE=${SOFFICE:-/Applications/LibreOffice.app/Contents/MacOS/soffice}
HTML=scripts/golden/office/lettera-di-prova.html
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# --infilter apre l'HTML come documento di testo (Writer), non come pagina web.
convert() { # estensione, filtro di scrittura, cartella
  "$SOFFICE" --headless --infilter="HTML (StarWriter)" --convert-to "$1:$2" \
    --outdir "$TMP" "$HTML" >/dev/null
  mkdir -p "tests/golden/$3"
  mv "$TMP/lettera-di-prova.$1" "tests/golden/$3/sorgente.$1"
}

convert docx "MS Word 2007 XML" da-docx
convert odt "writer8" da-odt
convert rtf "Rich Text Format" da-rtf
