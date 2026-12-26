# Come linux.sh e macos.sh, con l'installatore: è l'aggiornatore di oggi che lo lancia con /P /R /UPDATE.
$ErrorActionPreference = "Stop"
$config = "$env:APPDATA\lettera"
New-Item -ItemType Directory -Force foto, documenti, $config | Out-Null
function No($what) { Write-Host "NO: $what"; exit 1 }
function Si($what) { Write-Host "SÌ: $what" }
function Read-File($path) { Get-Content -Raw -Encoding utf8 $path -ErrorAction SilentlyContinue }
function Wait-For($seconds, $what) {
  foreach ($i in 1..$seconds) { if (& $what) { return $true }; Start-Sleep 1 }
  $false
}
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Photo($name) {
  $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
  [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
  $picture.Save("$PWD\foto\$name.png")
}
function Installed { @(Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" | Where-Object DisplayName -like "Lettera*") }
function Opens($ending) {
  $class = (Get-ItemProperty "HKCU:\Software\Classes\.$ending" -ErrorAction SilentlyContinue)."(default)"
  if ($class) { (Get-ItemProperty "HKCU:\Software\Classes\$class\shell\open\command" -ErrorAction SilentlyContinue)."(default)" }
}

Set-Content "documenti/Prova è.md" "un documento" -Encoding utf8
Set-Content "$config/lettera-settings.json" '{"welcomeSeen":true,"language":"it","themeMode":"dark"}'
Set-Content "$config/settings.json" '{"dailyWordGoal":777}'
# La stessa forma di `buildSessionSnapshot`: l'app di oggi la scrive prima di aggiornarsi.
$file = "$PWD\documenti\Prova è.md"
@{ version = 1; currentFolder = $null; sidebarOpen = $false; splitMode = $false; splitRatio = 0.5; activePaneIndex = 0
   panes = @(@{ paths = @($file); activePath = $file }, @{ paths = @(); activePath = $null }) } |
  ConvertTo-Json -Depth 5 | Set-Content "$config/session.json"

Start-Process (Get-ChildItem oggi/*setup.exe) -ArgumentList "/S" -Wait
$exe = "$env:LOCALAPPDATA\Lettera\lettera.exe"
if (-not (Test-Path $exe)) { No "l'app di oggi non è dove si pensa" }
"Oggi un .md si apre con: $(Opens md)"
$today = Start-Process $exe -PassThru
Start-Sleep 15
Photo "oggi"
if ($today.HasExited) { No "l'app di oggi si è chiusa" }
Stop-Process $today
Start-Sleep 2
Set-Content "$config/drafts.json" '{"version":1,"documents":[{"title":"Senza titolo","content":"<p>mai salvato</p>","mode":"rich"}]}'

$installer = Start-Process (Get-ChildItem pacchetti/*setup.exe) -ArgumentList "/P", "/R", "/UPDATE" -PassThru
if (-not $installer.WaitForExit(120000)) { Photo "fermo"; No "l'installatore aspetta qualcosa" }
$again = Wait-For 30 { Get-Process lettera -ErrorAction SilentlyContinue }
Start-Sleep 15
Photo "nuova"
if (-not $again) { No "l'app non si è riaperta" }
$app = Get-Process lettera -ErrorAction SilentlyContinue
if (-not $app) { No "l'app nuova si è chiusa" }
if ($app.Path -ne $exe) { No "si è aperto $($app.Path)" }
Si "l'installatore finisce da solo e l'app si riapre"

$all = Installed
if ($all.Count -ne 1 -or $all[0].DisplayVersion -ne "0.99.0") { No "app installate: $($all | Out-String)" }
Si "è installata una volta sola"
$command = Opens md
if ($command -ne "`"$exe`" `"%1`"") { No "un .md si apre con: $command" }
Si "i tipi di file aprono l'app nuova"

$settings = (Read-File "$config/settings.json") + (Read-File "$config/lettera-settings.json")
foreach ($entry in '"dailyWordGoal":\s*777', '"themeMode":\s*"dark"') {
  if ($settings -notmatch $entry) { No "si è persa un'impostazione: $entry" }
}
if ((Read-File "$config/session.json") -notmatch "Prova") { No "il documento non è aperto" }
$kept = Get-ChildItem "$config/recovery" -ErrorAction SilentlyContinue | Select-String "mai salvato"
if (-not $kept) { No "il documento senza file si è perso" }
if (-not (Test-Path "$config/drafts.json.old")) { No "drafts.json non è stato messo da parte" }
Si "impostazioni, documento aperto e documento senza file ci sono"

Stop-Process $app
Start-Sleep 2
Start-Process "$env:LOCALAPPDATA\Lettera\uninstall.exe" -ArgumentList "/S" -Wait
$gone = Wait-For 30 { -not (Test-Path $exe) }
if (-not $gone -or (Installed).Count -ne 0) { No "la disinstallazione ha lasciato l'app" }
if ((Opens md) -match "lettera.exe") { No "dopo la disinstallazione un .md si apre ancora con: $(Opens md)" }
if (-not (Test-Path "$config/settings.json")) { No "la disinstallazione ha tolto le impostazioni" }
Si "si disinstalla, e le impostazioni restano"
