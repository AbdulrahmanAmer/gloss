# Supply-chain gate, part 1: every crates.io package in Cargo.lock must be at least 7 days old.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools/crate-ages.ps1 [-Lock Cargo.lock] [-Out proof/crate-ages.txt] [-Days 7]
param([string]$Lock = "Cargo.lock", [string]$Out = "proof/crate-ages.txt", [int]$Days = 7)
$ErrorActionPreference = "Stop"
$text = Get-Content -Raw $Lock
$pkgs = [regex]::Matches($text, '(?ms)^\[\[package\]\]\s*name = "([^"]+)"\s*version = "([^"]+)"\s*source = "registry\+') | ForEach-Object { ,@($_.Groups[1].Value, $_.Groups[2].Value) }
$now = [DateTime]::UtcNow
$young = @(); $failed = @(); $lines = @(); $n = 0
foreach ($p in $pkgs) {
  $n++
  $url = "https://crates.io/api/v1/crates/$($p[0])/$($p[1])"
  $created = $null
  for ($try = 0; $try -lt 3 -and -not $created; $try++) {
    try { $r = Invoke-RestMethod -Uri $url -UserAgent "cargo-lock-age-check" -TimeoutSec 30; $created = [DateTime]::Parse($r.version.created_at).ToUniversalTime() }
    catch { Start-Sleep -Seconds 3 }
  }
  if (-not $created) { $failed += "$($p[0]) $($p[1])"; continue }
  $age = [math]::Floor(($now - $created).TotalDays)
  $lines += "{0,6} days  {1} {2}  ({3:yyyy-MM-dd})" -f $age, $p[0], $p[1], $created
  if ($age -lt $Days) { $young += "$($p[0]) $($p[1]) is $age days old" }
  Start-Sleep -Milliseconds 1000
}
$git = [regex]::Matches($text, '(?ms)^name = "([^"]+)"\s*version = "[^"]+"\s*source = "git\+([^"]+)"') | ForEach-Object { "git  $($_.Groups[1].Value)  $($_.Groups[2].Value)" }
$head = @("crate-ages: $Lock checked $($now.ToString('u'))", "registry packages: $($pkgs.Count)   checked: $($lines.Count)   lookups failed: $($failed.Count)   younger than $Days days: $($young.Count)", "")
$body = $head + ($young | ForEach-Object { "YOUNG  $_" }) + ($failed | ForEach-Object { "FAILED LOOKUP  $_" }) + "" + "git packages (age = the pinned commit's date):" + ($git | Sort-Object -Unique) + "" + ($lines | Sort-Object)
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
$body | Set-Content -Encoding utf8 $Out
$head[1]
if ($young.Count -gt 0 -or $failed.Count -gt 0) { exit 1 } else { exit 0 }
