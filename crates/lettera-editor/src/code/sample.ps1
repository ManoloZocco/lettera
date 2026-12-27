# Un commento
param([string]$Nome = "Lettera", [int]$Limite)
function Get-Parole {
  $testo = Get-Content -Path $Nome -Raw
  if ($testo -eq $null -or $Limite -gt 10) { return 42 }
  foreach ($p in $testo.Split(' ')) { Write-Host "Parola: $p" }
}
<# un
   blocco #>
$tabella = @{ a = 1; b = 'due' }
