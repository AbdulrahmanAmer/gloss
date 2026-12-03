# Fetches the one large file of the human voice when it is missing, then checks every voice file against assets/voice/SHA256SUMS.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools/get-voice.ps1 [-Dest <folder>]
# Exit 0: all four files are there and match. Exit 1: a file is missing or does not match.
param([string]$Dest = (Join-Path (Split-Path -Parent $PSScriptRoot) 'assets\voice'))
$ErrorActionPreference = 'Stop'
$sums = Join-Path (Split-Path -Parent $PSScriptRoot) 'assets\voice\SHA256SUMS'
$from = 'https://huggingface.co/gradium/phonon-31m-en/resolve/92741c5b07d085ff840e26fea8ce43110b87852f/'
New-Item -ItemType Directory -Force -Path $Dest | Out-Null
# Get-FileHash is not there in every PowerShell on this machine; .NET always is.
function Get-Sha256([string]$path) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $stream = [System.IO.File]::OpenRead($path)
    try { return ([BitConverter]::ToString($sha.ComputeHash($stream)) -replace '-', '').ToLower() } finally { $stream.Dispose(); $sha.Dispose() }
}
$bad = 0
foreach ($line in (Get-Content $sums)) {
    if ($line -notmatch '^([0-9a-f]{64}) \*?(.+)$') { continue }
    $want = $Matches[1]; $name = $Matches[2]
    $path = Join-Path $Dest $name
    if (-not (Test-Path $path)) {
        Write-Output "fetching $name"
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -Uri ($from + $name) -OutFile $path -UseBasicParsing
    }
    $got = Get-Sha256 $path
    if ($got -eq $want) { Write-Output "ok       $name" } else { Write-Output "MISMATCH $name  wanted $want  got $got"; $bad++ }
}
if ($bad -gt 0) { exit 1 }
# A script that ends without "exit" leaves the caller's $LASTEXITCODE as it was: say success out loud.
exit 0
