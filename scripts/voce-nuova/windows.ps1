# L'app nuova su Windows con tasti veri e NVDA, che scrive nel suo registro quello che direbbe.
# Uso: windows.ps1 <programma> <cartella di NVDA> <cartella degli esiti>
param($Exe, $Nvda, $Esiti)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$male = 0
$registro = "$Esiti\nvda.txt"
function Esito($nome, $bene) { $riga = $(if ($bene) { "SÌ  " } else { "NO  " }) + $nome; $riga; Add-Content "$Esiti\esiti.txt" $riga; if (-not $bene) { $script:male = 1 } }
Add-Type -Name Tastiera -Namespace Prova -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra); [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);'
$codici = @{ Home = 0x24; End = 0x23; Down = 0x28; Up = 0x26; Right = 0x27; Left = 0x25; Enter = 0x0D; Esc = 0x1B; Comma = 0xBC; S = 0x53; Ctrl = 0x11 }
# Come una tastiera vera. SendKeys blocca gli altri programmi mentre invia, e NVDA rispedisce i suoi tasti.
function Tasti([string[]]$tasti) {
  $premi = { param($nome, $su) $vk = $codici[$nome]; $altro = $(if ($vk -ge 0x23 -and $vk -le 0x28) { 1 } else { 0 })
    [Prova.Tastiera]::keybd_event($vk, [Prova.Tastiera]::MapVirtualKey($vk, 0), $altro + $su, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }
  foreach ($nome in $tasti) { & $premi $nome 0 }
  [array]::Reverse($tasti); foreach ($nome in $tasti) { & $premi $nome 2 }
  Start-Sleep -Milliseconds 1500 }
function Scrivi($testo) { [System.Windows.Forms.SendKeys]::SendWait($testo); Start-Sleep 2 }
function Testo { [IO.File]::ReadAllText("$PWD\prova\voce.md") }
function Leggi { $f = [IO.File]::Open($registro, "Open", "Read", "ReadWrite"); $r = New-Object IO.StreamReader $f; $r.ReadToEnd(); $r.Close() }
function Segna { $script:da = (Leggi).Length }
function Detto($cosa) { ((Leggi).Substring($script:da) -split "`n" | Where-Object { $_ -match "Speaking" }) -match $cosa }
function Foto($nome) {
  $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $p = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  [System.Drawing.Graphics]::FromImage($p).CopyFromScreen(0, 0, 0, 0, $p.Size); $p.Save("$Esiti\$nome.png") }

New-Item -ItemType Directory -Force prova/config, prova/nvda | Out-Null
$env:LETTERA_CONFIG = "$PWD\prova\config"
[IO.File]::WriteAllText("$PWD\prova\config\lettera-settings.json", '{"welcomeSeen":true,"language":"it"}')
[IO.File]::WriteAllText("$PWD\prova\voce.md", "# Titolo di prova`n`nPrimo paragrafo con la giraffa.`n`nSecondo paragrafo con il cammello.`n")
[IO.File]::WriteAllText("$PWD\prova\nvda\nvda.ini", "schemaVersion = 13`n[general]`n`tshowWelcomeDialogAtStartup = False`n`tplayStartAndExitSounds = False`n[update]`n`tautoCheck = False`n`taskedAllowUsageStats = True`n[speech]`n`tsynth = silence`n[braille]`n`tdisplay = noBraille`n")
$app = Start-Process $Exe -ArgumentList "`"$PWD\prova\voce.md`"" -PassThru -RedirectStandardError "$Esiti\app.txt"
Start-Sleep 15
(New-Object -ComObject WScript.Shell).AppActivate($app.Id) | Out-Null
Start-Sleep 2
Foto "aperta"

# Prima senza NVDA: i tasti, da soli.
Tasti Ctrl, Home; Tasti Down; Tasti End; Scrivi "Senza."; Tasti Ctrl, S
Esito "senza NVDA le frecce spostano il cursore" ((Testo) -match "giraffa\.Senza\.")

Start-Process "$Nvda\nvda.exe" -ArgumentList "--config-path=`"$PWD\prova\nvda`"", "--log-file=`"$registro`"", "--log-level=12", "--disable-addons"
Start-Sleep 15
(New-Object -ComObject WScript.Shell).AppActivate($app.Id) | Out-Null
Start-Sleep 2
Segna; Tasti Ctrl, Home; Tasti Down; Esito "NVDA legge il paragrafo dove arriva il cursore" (Detto "giraffa")
Segna; Tasti Down; Esito "NVDA legge il paragrafo dopo" (Detto "cammello")
Segna; Tasti Home; Tasti Right; Esito "NVDA dice la lettera" (Detto "'e'")
Segna; Tasti Ctrl, Right; Esito "NVDA dice la parola" (Detto "paragrafo")
Segna; Tasti Ctrl, Comma; Esito "NVDA dice il titolo delle impostazioni" (Detto "Impostazioni")
Foto "impostazioni"; Tasti Esc
Tasti Ctrl, End; Tasti Enter; Scrivi "Scrivo qui. è perché"; Tasti Ctrl, S; Start-Sleep 2
$testo = Testo; [IO.File]::WriteAllText("$Esiti\voce.md", $testo)
Esito "le lettere e gli accenti arrivano in un paragrafo nuovo" ($testo -match "cammello\.\s+Scrivo qui\. è perché")
Foto "fine"
$app.Refresh(); Esito "l'app è ancora aperta" (-not $app.HasExited)
if (-not $app.HasExited) { Stop-Process $app }
(Leggi) -split "`n" | Where-Object { $_ -match "Speaking|^ERROR" } | Set-Content "$Esiti\detto.txt"
exit $male
