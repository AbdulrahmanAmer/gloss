# Check 1, the part a double-click does: asks Windows to open a Markdown file with whatever program is the default
# for its type (the same request Explorer sends), then says which program came up and closes it.
param([Parameter(Mandatory = $true)][string]$File)
$ErrorActionPreference = 'Stop'
$before = @(Get-Process gloss -ErrorAction SilentlyContinue | ForEach-Object Id)
Start-Process -FilePath (Resolve-Path -LiteralPath $File).Path
Start-Sleep -Seconds 3
$new = @(Get-CimInstance Win32_Process -Filter "Name='gloss.exe'" | Where-Object { $before -notcontains $_.ProcessId })
if (-not $new.Count) { Write-Output 'NO gloss.exe came up'; exit 1 }
foreach ($p in $new) { Write-Output ("came up: " + $p.ExecutablePath); Write-Output ("with: " + $p.CommandLine); Stop-Process -Id $p.ProcessId -Force }
$choice = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.md\UserChoice' -ErrorAction SilentlyContinue).ProgId
Write-Output ("Windows' choice for .md: " + $choice)
