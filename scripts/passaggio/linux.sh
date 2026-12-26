#!/bin/bash
CONFIG="$HOME/.config/lettera"
. scripts/passaggio/comune.sh

# ── Le librerie: l'aggiornatore usa `dpkg -i` e `rpm -U`, che non scaricano niente ──
manca=0
sistema() { # sistema <immagine> <comando per mettere l'app di oggi> <comando per la nuova>
  echo "── $1"
  docker run --rm -v "$PWD:/w" -w /w "$1" sh -ec "($2) > /tmp/a 2>&1 || { tail -5 /tmp/a; exit 1; }
    if ! ($3) 2>&1; then echo 'NO: non si installa da sola'; exit 0; fi
    ldd /usr/bin/lettera /usr/lib/lettera/libraries/* | grep 'not found' || echo 'le librerie collegate ci sono tutte'
    ls /usr/share/applications | grep -i lettera" 2>&1 | tee foto/un-sistema.txt | tee -a foto/sistemi.txt
  if grep -qE '^NO|not found' foto/un-sistema.txt; then manca=1; fi
}
apt='apt-get update && apt-get install -y'
sistema ubuntu:24.04 "$apt ./oggi/*.deb" "dpkg -i pacchetti/*.deb"
sistema debian:13 "$apt ./oggi/*.deb" "dpkg -i pacchetti/*.deb"
# Fedora da rpm 6 rifiuta con `rpm -U` ciò che non è firmato: vale anche per gli aggiornamenti di oggi.
docker run --rm -v "$PWD:/w" -w /w fedora:latest sh -c 'rpm --version; rpm --eval %_pkgverify_level; rpm -U --test --nodeps oggi/*.rpm' || true
sistema fedora:latest "dnf install -y ./oggi/*.rpm" "rpm -U --nosignature pacchetti/*.rpm"

# ── Il passaggio, con le finestre ──
sudo apt-get install -y ./oggi/*.deb > /dev/null
prima
cat > passa.sh <<'FINE'
CONFIG="$HOME/.config/lettera"
. scripts/passaggio/comune.sh
openbox &
sleep 1
lettera > foto/oggi.log 2>&1 &
sleep 15
import -window root foto/oggi.png
pkill -x lettera || no "l'app di oggi si è chiusa"
aspetta 20 sh -c '! pgrep -x lettera' || no "l'app di oggi non si chiude"
bozza
sudo dpkg -i pacchetti/*.deb
[ "$(dpkg-query -W -f '${Version}' lettera)" = 0.99.0 ] || no "la versione non è cambiata"
[ "$(ls /usr/share/applications | grep -ic lettera)" = 1 ] || no "nel menu ci sono due voci"
lettera > foto/nuova.log 2>&1 &
sleep 15
import -window root foto/nuova.png
xdotool search --onlyvisible --class lettera getwindowname || no "la finestra non si vede: $(cat foto/nuova.log)"
si "l'app nuova si apre al posto di quella di oggi"
dopo
pkill -x lettera
FINE
xvfb-run -a -s "-screen 0 1280x800x24" bash passa.sh
[ $manca = 0 ] || no "in un sistema mancano delle librerie"
