# L'app nuova su Windows con tasti veri e NVDA, che scrive nel suo registro quello che direbbe.
# Uso: windows.ps1 <programma> <cartella di NVDA> <cartella degli esiti>
param($Exe, $Nvda, $Esiti)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$male = 0
$registro = "$Esiti\nvda.txt"
function Esito($nome, $bene) { $riga = $(if ($bene) { "SÌ  " } else { "NO  " }) + $nome; $riga; Add-Content "$Esiti\esiti.txt" $riga; if (-not $bene) { $script:male = 1 } }
function Tasti($tasti) { [System.Windows.Forms.SendKeys]::SendWait($tasti); Start-Sleep -Milliseconds 1500 }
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
Start-Process "$Nvda\nvda.exe" -ArgumentList "--config-path=`"$PWD\prova\nvda`"", "--log-file=`"$registro`"", "--log-level=12", "--disable-addons"
Start-Sleep 15
$app = Start-Process $Exe -ArgumentList "`"$PWD\prova\voce.md`"" -PassThru -RedirectStandardError "$Esiti\app.txt"
Start-Sleep 15
(New-Object -ComObject WScript.Shell).AppActivate($app.Id) | Out-Null
Start-Sleep 2
Foto "aperta"

Segna; Tasti "^{HOME}"; Tasti "{DOWN}"; Esito "NVDA legge il paragrafo dove arriva il cursore" (Detto "giraffa")
Segna; Tasti "{DOWN}"; Esito "NVDA legge il paragrafo dopo" (Detto "cammello")
Segna; Tasti "{HOME}"; Tasti "{RIGHT}"; Esito "NVDA dice la lettera" (Detto "'e'")
Segna; Tasti "^{RIGHT}"; Esito "NVDA dice la parola" (Detto "paragrafo")
Segna; Tasti "^,"; Esito "NVDA dice il titolo delle impostazioni" (Detto "Impostazioni")
Foto "impostazioni"; Tasti "{ESC}"
Tasti "^{END}"; Tasti "{ENTER}"; Tasti "Scrivo qui. è perché"; Tasti "^s"; Start-Sleep 2
$testo = [IO.File]::ReadAllText("$PWD\prova\voce.md"); [IO.File]::WriteAllText("$Esiti\voce.md", $testo)
Esito "le lettere e gli accenti arrivano nel file" ($testo -match "Scrivo qui\. è perché")
Foto "fine"
$app.Refresh(); Esito "l'app è ancora aperta" (-not $app.HasExited)
if (-not $app.HasExited) { Stop-Process $app }
(Leggi) -split "`n" | Where-Object { $_ -match "Speaking|^ERROR" } | Set-Content "$Esiti\detto.txt"
exit $male
