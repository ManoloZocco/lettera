#!/bin/bash
# L'app nuova su Linux con tasti veri: Orca, che scrive su un file quello che direbbe, gli
# accenti e la scrittura giapponese con IBus. Va dentro xvfb-run e dbus-run-session.
# Uso: linux.sh <programma> <cartella degli esiti>
app=$1 esiti=$(realpath "$2") male=0
export LETTERA_CONFIG="$PWD/prova/config" GTK_IM_MODULE=ibus XMODIFIERS=@im=ibus LC_ALL=C.UTF-8
mkdir -p "$LETTERA_CONFIG"
echo '{"welcomeSeen":true,"language":"it"}' > "$LETTERA_CONFIG/lettera-settings.json"
printf '# Titolo di prova\n\nPrimo paragrafo con la giraffa.\n\nSecondo paragrafo con il cammello.\n' > prova/voce.md

esito() { if [ "$2" = 0 ]; then echo "SÌ  $1"; else echo "NO  $1"; male=1; fi | tee -a "$esiti/esiti.txt"; [ "$2" = 0 ] || male=1; }
tasti() { xdotool key --clearmodifiers --delay 120 "$@"; sleep 1.2; }
# Orca scrive il suo registro a blocchi: le attese si segnano con gli orari, e si guardano alla fine.
segna() { da=$(date +%T.%N); }
attesa() { echo "$da|$(date +%T.%N)|$1|$2" >> "$esiti/attese.txt"; }

# Mozc parte spento: così parte in hiragana.
mkdir -p ~/.config/mozc
printf 'engines { name: "mozc-jp" longname: "Mozc" layout: "default" layout_variant: "" layout_option: "" rank: 80 }\nactive_on_launch: True\n' > ~/.config/mozc/ibus_config.textproto

# Senza una scheda audio la sintesi vocale si ferma, e Orca con lei.
pulseaudio --start --exit-idle-time=-1; pactl load-module module-null-sink > /dev/null
openbox & sleep 1
gsettings set org.gnome.desktop.interface toolkit-accessibility true
ibus-daemon --xim --daemonize --replace; sleep 2
touch "$esiti/orca.txt"
orca --replace --debug-file="$esiti/orca.txt" > "$esiti/orca-uscita.txt" 2>&1 & sleep 8
"$app" "$PWD/prova/voce.md" > "$esiti/app.txt" 2>&1 & pid=$!
sleep 12
import -window root "$esiti/aperta.png"
timeout 40 python3 "$(dirname "$0")/albero.py" > "$esiti/albero.txt" 2>&1
grep -q "giraffa" "$esiti/albero.txt"; esito "il testo è nell'albero dell'accessibilità" $?
grep -q "13 parole" "$esiti/albero.txt"; esito "i conteggi della barra di stato si leggono" $?

# All'apertura Orca ha guardato per ultima la scheda: il primo passo nel testo per lui è un cambio di
# posto, e non lo legge. Dal secondo in poi sì.
tasti ctrl+End; segna; tasti ctrl+Home; tasti Down; attesa giraffa "Orca legge il paragrafo dove arriva il cursore"
segna; tasti Down; attesa cammello "Orca legge il paragrafo dopo"
segna; tasti Home; tasti Right; attesa "'e'" "Orca dice la lettera"
segna; tasti ctrl+Right; attesa secondo "Orca dice la parola"
segna; tasti ctrl+comma; attesa generali "Orca dice dove si arriva nelle impostazioni"
# Il titolo di un riquadro Orca lo dà al braille, e non alla voce.
attesa "BRAILLE LINE.*Impostazioni dialog" "Orca sa di essere nelle impostazioni"
import -window root "$esiti/impostazioni.png"; tasti Escape

tasti ctrl+End; tasti Return
xdotool type --delay 90 "Scrivo qui. "; sleep 1
setxkbmap us -variant intl; sleep 1
tasti dead_grave e; tasti dead_acute e; tasti dead_diaeresis u
setxkbmap us; sleep 1
tasti ctrl+s; sleep 2
cat prova/voce.md > "$esiti/voce.md"
grep -q "Scrivo qui\." prova/voce.md; esito "le lettere arrivano nel file" $?
grep -q "èéü" prova/voce.md; esito "gli accenti morti" $?

ibus list-engine > "$esiti/motori.txt"; ibus engine mozc-jp; sleep 3; ibus engine >> "$esiti/esiti.txt"
tasti Return; xdotool type --delay 150 "nihongo"; sleep 1
import -window root "$esiti/composizione.png"
tasti space; import -window root "$esiti/candidati.png"; tasti Return; sleep 1
tasti ctrl+s; sleep 2
cat prova/voce.md > "$esiti/voce.md"
grep -q "日本語" prova/voce.md; esito "la scrittura giapponese" $?
grep -q "nihongo\|にほんご" prova/voce.md; [ $? = 1 ]; esito "niente resti della composizione" $?
ibus engine libpinyin; sleep 3; ibus engine >> "$esiti/esiti.txt"
tasti Return; xdotool type --delay 150 "nihao"; sleep 1
import -window root "$esiti/pinyin.png"; tasti space; tasti ctrl+s; sleep 2
cat prova/voce.md > "$esiti/voce.md"
grep -q "你好" prova/voce.md; esito "la scrittura cinese" $?
import -window root "$esiti/fine.png"
kill -0 $pid; esito "l'app è ancora aperta" $?
kill $pid; pkill -TERM -f bin/orca; sleep 4
grep -a "SPEECH OUTPUT" "$esiti/orca.txt" > "$esiti/detto.txt"
while IFS='|' read -r da a che nome; do
  awk -v da="$da" -v a="$a" '$1 >= da && $1 <= a' "$esiti/orca.txt" | grep -a "SPEECH OUTPUT\|BRAILLE LINE" | grep -qi -- "$che"; esito "$nome" $?
done < "$esiti/attese.txt"
exit $male
