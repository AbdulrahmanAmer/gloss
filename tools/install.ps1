# Rebuilds Gloss and installs it for this user only:
#   %LOCALAPPDATA%\Programs\Gloss\gloss.exe and gloss-pdf.exe, the human voice (folder voice), a Start menu entry,
#   and the .md file type.
# Run again at any time: it replaces the same files at the same path.
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $env:LOCALAPPDATA 'Programs\Gloss'
$exe = Join-Path $dest 'gloss.exe'
$progId = 'Gloss.Markdown'
$exts = @('.md', '.markdown')

if (-not $SkipBuild) {
    Push-Location $repo
    try {
        cargo build --release --workspace
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    } finally { Pop-Location }
}

New-Item -ItemType Directory -Force -Path $dest | Out-Null
# An old copy that still runs cannot be overwritten, but it can be renamed. It is removed on a later run.
Get-ChildItem $dest -Filter '*.old-*' -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item $_.FullName -Force -ErrorAction SilentlyContinue }
foreach ($name in @('gloss.exe', 'gloss-pdf.exe')) {
    $from = Join-Path $repo "target\release\$name"
    if (-not (Test-Path $from)) { throw "Not built: $from" }
    $to = Join-Path $dest $name
    if (Test-Path $to) {
        try { Remove-Item $to -Force } catch { Rename-Item $to ("$name.old-" + [DateTime]::Now.Ticks) }
    }
    Copy-Item $from $to -Force
    Write-Output ("installed " + $to + "  " + (Get-Item $to).Length + " bytes")
}

# The human voice. Without its files Gloss speaks in the Windows voice, so a missing or wrong file is said, not fatal.
& (Join-Path $PSScriptRoot 'get-voice.ps1') | Out-Null
$voiceTo = Join-Path $dest 'voice'
if ($LASTEXITCODE -eq 0) {
    New-Item -ItemType Directory -Force -Path $voiceTo | Out-Null
    Copy-Item (Join-Path $repo 'assets\voice\*') $voiceTo -Force
    Write-Output ("installed " + $voiceTo + "  " + (Get-ChildItem $voiceTo | Measure-Object -Property Length -Sum).Sum + " bytes (the human voice)")
} else {
    if (Test-Path $voiceTo) { Remove-Item $voiceTo -Recurse -Force }
    Write-Output "NO HUMAN VOICE: tools/get-voice.ps1 failed; Gloss will speak in the Windows voice"
}

# Start menu entry.
$lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Gloss.lnk'
$shell = New-Object -ComObject WScript.Shell
$s = $shell.CreateShortcut($lnk)
$s.TargetPath = $exe
$s.WorkingDirectory = $dest
$s.Description = 'Gloss: Markdown reader, editor and explainer'
$s.Save()
Write-Output "start menu $lnk"

# File type, in this user's part of the registry only.
$cls = 'HKCU:\Software\Classes'
$open = '"' + $exe + '" "%1"'
function Set-Default([string]$key, [string]$value) {
    New-Item -Path $key -Force | Out-Null
    Set-Item -Path $key -Value $value
}
Set-Default "$cls\$progId" 'Markdown file'
Set-Default "$cls\$progId\DefaultIcon" ('"' + $exe + '",0')
Set-Default "$cls\$progId\shell\open\command" $open
Set-Default "$cls\Applications\gloss.exe\shell\open\command" $open
New-ItemProperty -Path "$cls\Applications\gloss.exe" -Name 'FriendlyAppName' -Value 'Gloss' -Force | Out-Null
New-Item -Path "$cls\Applications\gloss.exe\SupportedTypes" -Force | Out-Null
$cap = 'HKCU:\Software\Gloss\Capabilities'
New-Item -Path "$cap\FileAssociations" -Force | Out-Null
New-ItemProperty -Path $cap -Name 'ApplicationName' -Value 'Gloss' -Force | Out-Null
New-ItemProperty -Path $cap -Name 'ApplicationDescription' -Value 'Markdown reader, editor and explainer' -Force | Out-Null
New-Item -Path 'HKCU:\Software\RegisteredApplications' -Force | Out-Null
New-ItemProperty -Path 'HKCU:\Software\RegisteredApplications' -Name 'Gloss' -Value 'Software\Gloss\Capabilities' -Force | Out-Null
foreach ($e in $exts) {
    Set-Default "$cls\$e" $progId
    New-Item -Path "$cls\$e\OpenWithProgids" -Force | Out-Null
    New-ItemProperty -Path "$cls\$e\OpenWithProgids" -Name $progId -Value '' -Force | Out-Null
    New-ItemProperty -Path "$cls\Applications\gloss.exe\SupportedTypes" -Name $e -Value '' -Force | Out-Null
    New-ItemProperty -Path "$cap\FileAssociations" -Name $e -Value $progId -Force | Out-Null
    # Windows keeps the user's earlier choice in UserChoice, guarded by a hash, so it cannot be rewritten.
    # It can be removed. With no UserChoice, Windows uses the file type set above.
    $parent = "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$e"
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($parent, $true)
    if ($k) {
        $uc = $k.OpenSubKey('UserChoice')
        if ($uc) {
            $was = $uc.GetValue('ProgId')
            $uc.Close()
            if ($was -ne $progId) {
                try { $k.DeleteSubKey('UserChoice'); Write-Output "$e : removed the earlier choice ($was)" }
                catch { Write-Output "$e : could NOT remove the earlier choice ($was): $($_.Exception.Message)" }
            }
        }
        $k.Close()
    }
}
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class GlossShell {
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int eventId, uint flags, IntPtr a, IntPtr b);
}
"@
[GlossShell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
& (Join-Path $PSScriptRoot 'assoc-query.ps1')
