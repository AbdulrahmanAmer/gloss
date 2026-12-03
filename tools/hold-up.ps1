# Opens every .md file under a folder with one Gloss build, one at a time, and writes down if the window came up and stayed up.
# A file named "deleted*.md" is deleted while it is open. Pictures are taken from the window itself (tools/peek.ps1).
param([Parameter(Mandatory = $true)][string]$Exe, [Parameter(Mandatory = $true)][string]$Folder, [Parameter(Mandatory = $true)][string]$Shots, [Parameter(Mandatory = $true)][string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Shots | Out-Null
$peek = Join-Path $PSScriptRoot 'peek.ps1'
$lines = @()
$n = 0
foreach ($f in @(Get-ChildItem -LiteralPath $Folder -Filter *.md -Recurse | Sort-Object Name)) {
    $n++
    $shot = Join-Path $Shots ('11-hold-' + $n + '.png')
    $steps = if ($f.Name -like 'deleted*') { 'wait:2500||delete:' + $f.FullName + '||wait:3500||shot:' + $shot } else { 'wait:3000||shot:' + $shot }
    $lines += ('case ' + $n + ': ' + $f.FullName + ' (' + $f.Length + ' bytes)')
    $lines += ((& $peek -Exe $Exe -File $f.FullName -Steps $steps 2>&1 | Out-String).Trim() -split "\r?\n")
    if ($f.Name -like 'deleted*') { $lines += ('file still on disk: ' + (Test-Path -LiteralPath $f.FullName)) }
    $lines += ''
}
[IO.File]::WriteAllText($Out, (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
Write-Output ('cases: ' + $n)
