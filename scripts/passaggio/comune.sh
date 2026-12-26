# Ciò che c'era prima del passaggio, e ciò che deve esserci dopo. Vuole CONFIG, la cartella delle
# impostazioni dell'app di oggi.
set -euo pipefail
mkdir -p foto documenti "$CONFIG"

no() { echo "NO: $*"; exit 1; }
si() { echo "SÌ: $*"; }

prima() {
  echo "un documento" > "documenti/Prova è.md"
  cat > "$CONFIG/lettera-settings.json" <<FINE
{"welcomeSeen":true,"language":"it","themeMode":"dark"}
FINE
  echo '{"dailyWordGoal":777}' > "$CONFIG/settings.json"
  # La stessa forma di `buildSessionSnapshot`: l'app di oggi la scrive prima di aggiornarsi.
  local file="$PWD/documenti/Prova è.md"
  cat > "$CONFIG/session.json" <<FINE
{"version":1,"currentFolder":null,"sidebarOpen":false,"splitMode":false,"splitRatio":0.5,"activePaneIndex":0,
"panes":[{"paths":["$file"],"activePath":"$file"},{"paths":[],"activePath":null}]}
FINE
}

# Un documento senza file, come lo lascia l'app di oggi quando si chiude male.
bozza() {
  echo '{"version":1,"documents":[{"title":"Senza titolo","content":"<p>mai salvato</p>","mode":"rich"}]}' > "$CONFIG/drafts.json"
}

dopo() {
  cat "$CONFIG/settings.json" "$CONFIG/lettera-settings.json" > insieme.txt
  for voce in '"dailyWordGoal": *777' '"themeMode": *"dark"'; do
    grep -qE "$voce" insieme.txt || no "si è persa un'impostazione: $voce"
  done
  si "le impostazioni ci sono"
  grep -q "Prova" "$CONFIG/session.json" || no "il documento non è aperto"
  si "il documento è aperto"
  grep -rq "mai salvato" "$CONFIG/recovery" || no "il documento senza file si è perso"
  [ -e "$CONFIG/drafts.json.old" ] || no "drafts.json non è stato messo da parte"
  si "il documento senza file è riaperto"
}

aspetta() { # aspetta <secondi> <comando…>
  local volte=$1; shift
  for _ in $(seq "$volte"); do "$@" > /dev/null 2>&1 && return 0; sleep 1; done
  return 1
}
