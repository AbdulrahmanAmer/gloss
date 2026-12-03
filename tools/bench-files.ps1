# Cold-start bench of one Gloss build on real files. -Files "<a>|<b>" (| between files). Uses tools/bench-ready.ps1.
param([Parameter(Mandatory = $true)][string]$Exe, [Parameter(Mandatory = $true)][string]$Files, [int]$Runs = 10)
$ErrorActionPreference = 'Stop'
foreach ($f in ($Files -split '\|')) {
    $path = $f.Replace('/', '\')
    Write-Output ('FILE ' + $path + ' (' + (Get-Item -LiteralPath $path).Length + ' bytes), runs: ' + $Runs)
    & (Join-Path $PSScriptRoot 'bench-ready.ps1') -Exe $Exe -Runs $Runs -AppArgs @('"' + $path + '"')
}
