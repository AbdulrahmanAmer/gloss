# Starts Gloss through peek.ps1 on a machine that looks as if it has no Claude program:
# PATH is cut to Windows only and the home folder is an empty one. Nothing on disk is changed.
# With -SignedOut the Claude program stays reachable but is given an empty settings folder, so it has no sign-in.
param([Parameter(Mandatory = $true)][string]$Exe, [string]$File, [string[]]$Steps = @(), [Parameter(Mandatory = $true)][string]$EmptyHome, [switch]$SignedOut)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $EmptyHome | Out-Null
if ($SignedOut) {
    $env:CLAUDE_CONFIG_DIR = $EmptyHome
} else {
    $env:PATH = $env:SystemRoot + '\System32;' + $env:SystemRoot
    $env:USERPROFILE = $EmptyHome
    $env:HOME = $EmptyHome
}
& (Join-Path $PSScriptRoot 'peek.ps1') -Exe $Exe -File $File -Steps $Steps
