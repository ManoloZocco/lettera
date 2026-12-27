#!/bin/sh
# Un commento
NOME="Lettera"
conta() {
  local file=$1
  if [ -f "$file" ] && [ "$#" -gt 0 ]; then
    echo "Parole: $(wc -w < "$file")" | tr a-z A-Z
  else
    printf '%s\n' "${NOME:-niente}" >&2
    exit 1
  fi
}
for f in *.md; do
  conta "$f" || true
done
export PATH=/usr/bin:$PATH
