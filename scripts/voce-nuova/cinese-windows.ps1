# La scrittura cinese di Microsoft (pinyin) nell'app nuova: si installa la lingua, si apre l'app e si
# scrive con tasti veri. Da lanciare su un PC: nella CI la lingua non finisce mai di installarsi.
# Uso: cinese-windows.ps1 <programma> <cartella degli esiti>
param($Exe, $Esiti)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name Tastiera -Namespace Prova -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra); [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type); [DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr w, System.IntPtr p); [DllImport("user32.dll")] public static extern System.IntPtr GetKeyboardLayout(uint thread);'
function Tasto($vk, $su) { [Prova.Tastiera]::keybd_event($vk, [Prova.Tastiera]::MapVirtualKey($vk, 0), $su, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }
function Scrivi($lettere) { foreach ($c in $lettere.ToUpper().ToCharArray()) { Tasto ([byte]$c) 0; Tasto ([byte]$c) 2; Start-Sleep -Milliseconds 120 } }
function Foto($nome) {
  $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $p = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  [System.Drawing.Graphics]::FromImage($p).CopyFromScreen(0, 0, 0, 0, $p.Size); $p.Save("$Esiti\$nome.png") }

"installo la lingua: $(Get-Date -Format T)"
Install-Language zh-CN | Out-String
"installata: $(Get-Date -Format T)"
Set-WinUserLanguageList zh-CN -Force
Start-Process ctfmon.exe -ErrorAction SilentlyContinue
Start-Sleep 5
New-Item -ItemType Directory -Force prova/config | Out-Null
$env:LETTERA_CONFIG = "$PWD\prova\config"
Remove-Item prova/config/session.json -ErrorAction SilentlyContinue
[IO.File]::WriteAllText("$PWD\prova\config\lettera-settings.json", '{"welcomeSeen":true,"language":"it"}')
[IO.File]::WriteAllText("$PWD\prova\cinese.md", "")
$app = Start-Process $Exe -ArgumentList "`"$PWD\prova\cinese.md`"" -PassThru -RedirectStandardError "$Esiti\app-cinese.txt"
Start-Sleep 12
(New-Object -ComObject WScript.Shell).AppActivate($app.Id) | Out-Null
Start-Sleep 2
$thread = [Prova.Tastiera]::GetWindowThreadProcessId([Prova.Tastiera]::GetForegroundWindow(), [IntPtr]::Zero)
"tastiera: {0:x}" -f [Prova.Tastiera]::GetKeyboardLayout($thread).ToInt64()
Scrivi "nihao"; Start-Sleep 2; Foto "cinese-composizione"
Tasto 0x20 0; Tasto 0x20 2; Start-Sleep 1
Tasto 0x11 0; Tasto 0x53 0; Tasto 0x53 2; Tasto 0x11 2; Start-Sleep 3
Foto "cinese"
$testo = [IO.File]::ReadAllText("$PWD\prova\cinese.md"); [IO.File]::WriteAllText("$Esiti\cinese.md", $testo)
$bene = $testo.Trim() -eq "你好"
$riga = $(if ($bene) { "SÌ  " } else { "NO  " }) + "la scrittura cinese"
$riga; Add-Content "$Esiti\esiti.txt" $riga
if (-not $app.HasExited) { Stop-Process $app }
exit $(if ($bene) { 0 } else { 1 })
