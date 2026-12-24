#!/usr/bin/env bash
# Records the real thesaurus answers for the words of the demo's story and of
# the scenes' documents, into src/demo/seed/thesaurus.json (Italian) and
# thesaurus.en.json (?lang=en). Run it again after changing the chapters, the
# scenes' documents or the thesaurus data (src-tauri/resources/thesaurus).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# lang, chapters folder, scenes' folder, output file, a few more words a visitor may try.
record() {
  local lang="$1" chapters="$2" drafts="$3" out="$4" extra="$5"
  # Every word of four letters or more in the chapters and the scenes' documents, plus the extra ones.
  cat "$chapters"/*.md "$drafts"/*.md |
    tr '[:upper:]' '[:lower:]' | tr -cs "a-zàèéìòù" '\n' | awk 'length >= 4' |
    cat - <(tr ' ' '\n' <<< "$extra") |
    sort -u > "$tmp/parole-$lang.txt"
  (cd "$root/src-tauri" &&
    DEMO_WORDS_FILE="$tmp/parole-$lang.txt" DEMO_THESAURUS_OUT="$out" DEMO_THESAURUS_LANG="$lang" \
      cargo test -p lettera-thesaurus dump_for_demo -- --ignored --quiet)
  echo "Parole registrate ($lang): $(python3 -c "import json,sys;print(len(json.load(open(sys.argv[1]))))" "$out")"
}

seed="$root/src/demo/seed"
record it "$seed/racconto/Capitoli" "$seed/racconto/Prove" "$seed/thesaurus.json" "sognavamo silenzio"
record en "$seed/racconto-en/Chapters" "$seed/racconto-en/Drafts" "$seed/thesaurus.en.json" "dreamed silence"
