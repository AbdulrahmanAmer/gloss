# Runs N cold starts (a fresh process each time) of an exe that prints {"epoch_ms":...} at its first painted frame.
# Usage: powershell -File tools/bench-start.ps1 <exe> <file.md> [runs=10] [extra args...]
# Each start is: <exe> <file.md> --bench [extra args...]
# Prints each launch-to-first-frame time and the median. Launch time is taken just before the process is created.
# A start that prints no epoch_ms line is printed as FAILED and the exit code is 1. A start is stopped after 60 s.
# Every argument is taken by its place (there is no param block), so an extra arg such as -x is passed on as it is.
# Gloss itself has no --bench switch: for a build on Rune use tools/bench-ready.ps1.
$ErrorActionPreference = 'Stop'
$Exe = [string]$args[0]
$File = [string]$args[1]
$Runs = 10
if ($args.Count -gt 2 -and [string]$args[2] -ne '') { $Runs = [int]$args[2] }
if (-not $Exe -or -not $File) {
    Write-Output 'Usage: powershell -File tools/bench-start.ps1 <exe> <file.md> [runs=10] [extra args...]'
    exit 2
}
$extra = @()
if ($args.Count -gt 3) { $extra = @($args[3..($args.Count - 1)] | ForEach-Object { [string]$_ }) }
$utf8 = New-Object Text.UTF8Encoding $false

# One argument as Windows wants it on a command line (the rules of CommandLineToArgvW).
function Format-Arg([string]$a) {
    if ($a -ne '' -and $a -notmatch '[\s"]') { return $a }
    $a = [regex]::Replace($a, '(\\*)"', '$1$1\"')
    $a = [regex]::Replace($a, '(\\+)$', '$1$1')
    return '"' + $a + '"'
}

function First([string]$s, [int]$n) { if ($s.Length -gt $n) { $s.Substring(0, $n) } else { $s } }

$commandLine = (@(@($File, '--bench') + $extra) | ForEach-Object { Format-Arg $_ }) -join ' '
$times = @()
$failed = $false
for ($i = 0; $i -le $Runs; $i++) {
    $start = New-Object Diagnostics.ProcessStartInfo
    $start.FileName = $Exe
    $start.Arguments = $commandLine
    $start.WorkingDirectory = (Get-Location).ProviderPath
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = $utf8
    $start.StandardErrorEncoding = $utf8
    $p = New-Object Diagnostics.Process
    $p.StartInfo = $start
    $status = $null; $out = ''; $err = ''
    $t0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    try {
        [void]$p.Start()
        $p.StandardInput.Close()
        $readOut = $p.StandardOutput.ReadToEndAsync()
        $readErr = $p.StandardError.ReadToEndAsync()
        if ($p.WaitForExit(60000)) {
            $p.WaitForExit()
            $status = $p.ExitCode
        } else {
            try { $p.Kill() } catch {}
            [void]$p.WaitForExit(5000)
        }
        if ($readOut.Wait(5000)) { $out = [string]$readOut.Result }
        if ($readErr.Wait(5000)) { $err = [string]$readErr.Result }
    } catch {
        # The exe could not be started: the run is printed as FAILED below, with no status.
    } finally {
        $p.Dispose()
    }
    $line = @($out -split "`n" | Where-Object { $_.Contains('epoch_ms') }) | Select-Object -First 1
    if (-not $line) {
        $what = [ordered]@{ status = $status; stdout = (First $out 300); stderr = (First $err 300) } | ConvertTo-Json -Compress
        Write-Output "run $i FAILED $what"
        $failed = $true
        continue
    }
    $j = $line | ConvertFrom-Json
    $ms = $j.epoch_ms - $t0
    $json = $j | ConvertTo-Json -Compress -Depth 10
    if ($i -eq 0) { Write-Output "priming run (not counted): $ms ms $json"; continue }
    $times += $ms
    Write-Output "run $i $ms ms $json"
}
$sorted = @($times | Sort-Object)
$n = $sorted.Count
if ($n -eq 0) { $min = 'undefined'; $max = 'undefined'; $median = 'NaN' }
else {
    $min = $sorted[0]; $max = $sorted[$n - 1]
    if ($n % 2) { $median = $sorted[($n - 1) / 2] } else { $median = ($sorted[$n / 2 - 1] + $sorted[$n / 2]) / 2 }
}
Write-Output "file: $File"
Write-Output "runs: $n min: $min max: $max MEDIAN launch-to-first-frame ms: $median"
if ($failed) { exit 1 }
