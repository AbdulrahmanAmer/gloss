# Opens a PDF in Microsoft Edge (guest mode in its own profile folder: no sign-in, no other Edge window touched), takes a screenshot, closes Edge again.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools/shot-pdf.ps1 -Pdf <file.pdf> -Out <shot.png> [-WaitMs 7000]
param([Parameter(Mandatory)][string]$Pdf, [Parameter(Mandatory)][string]$Out, [int]$WaitMs = 7000)
$ErrorActionPreference = "Stop"
$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { Write-Error "Microsoft Edge not found"; exit 2 }
$profile = Join-Path $env:TEMP ("gloss-edge-" + [guid]::NewGuid().ToString("N"))
$url = ([uri](Resolve-Path $Pdf).Path).AbsoluteUri
$p = Start-Process -FilePath $edge -ArgumentList "--user-data-dir=`"$profile`"", "--guest", "--no-first-run", "--no-default-browser-check", "--disable-sync", "--disable-features=msImplicitSignin", "--start-maximized", "--new-window", $url -PassThru
Start-Sleep -Milliseconds $WaitMs
& "$env:USERPROFILE\.claude\bench\agent-desktop\shot.ps1" -Out $Out
Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like "*$profile*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 800
Remove-Item -Recurse -Force $profile -ErrorAction SilentlyContinue
$left = @(Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object { $_.CommandLine -like "*$profile*" }).Count
"shot: $Out  edge processes left from this run: $left  profile folder left: $(Test-Path $profile)"
