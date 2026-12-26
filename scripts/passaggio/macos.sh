#!/bin/bash
CONFIG="$HOME/Library/Application Support/lettera"
. scripts/passaggio/comune.sh
app=/Applications/Lettera.app
tar -xzf oggi/*.app.tar.gz -C /Applications
prima
open -a "$app" "$PWD/documenti/Prova è.md"
aspetta 60 grep -q Prova "$CONFIG/session.json" || no "l'app di oggi non ha aperto il documento"
sleep 3
screencapture -x foto/oggi.png
pkill -x lettera
aspetta 20 sh -c '! pgrep -x lettera' || no "l'app di oggi non si chiude"
bozza

# Come `install_inner` dell'aggiornatore: la cartella nuova prende il posto della vecchia, e si riapre
# il programma con lo stesso percorso.
nuova=$(mktemp -d)
tar -xzf pacchetti/Lettera.app.tar.gz -C "$nuova"
rm -r "$app"
mv "$nuova/Lettera.app" "$app"
codesign --verify --strict --deep "$app" || no "la firma si è rotta"
"$app/Contents/MacOS/lettera" > foto/nuova.log 2>&1 &
sleep 20
screencapture -x foto/nuova.png
pgrep -x lettera > /dev/null || no "l'app nuova si è chiusa: $(cat foto/nuova.log)"
[ "$(defaults read "$app/Contents/Info" CFBundleIdentifier)" = com.lettera.editor ] || no "identificativo diverso"
[ "$(defaults read "$app/Contents/Info" CFBundleShortVersionString)" = 0.99.0 ] || no "versione diversa"
si "l'app nuova si apre al posto di quella di oggi"
dopo
