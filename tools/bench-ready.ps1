# Cold-start bench for an app built on Rune: launch to the first frame being ready.
# Usage: powershell -File tools/bench-ready.ps1 -Exe <path> [-Runs 10] [-AppArgs a,b]
# Rune writes $RUNE_READY_DIR/<name>.<pid> after its first frame (ready_ms = its own count from process start).
# "outside_ms" is measured from outside the app: ready file creation time minus the OS process start time.
param([Parameter(Mandatory=$true)][string]$Exe, [int]$Runs = 10, [string[]]$AppArgs = @())
$dir = Join-Path $env:TEMP ("rune-ready-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $dir | Out-Null
$env:RUNE_READY_DIR = $dir
$inside = @(); $outside = @()
for ($i = 0; $i -le $Runs; $i++) {
  Get-ChildItem $dir | Remove-Item -Force
  if ($AppArgs.Count -gt 0) { $p = Start-Process -FilePath $Exe -ArgumentList $AppArgs -PassThru } else { $p = Start-Process -FilePath $Exe -PassThru }
  $f = $null; $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt 15000) { $f = Get-ChildItem $dir | Select-Object -First 1; if ($f) { break }; Start-Sleep -Milliseconds 5 }
  if (-not $f) { Write-Output "run ${i}: NO READY FILE in 15 s"; try { Stop-Process -Id $p.Id -Force } catch {}; continue }
  $sw2 = [Diagnostics.Stopwatch]::StartNew()
  while ($f.Name -like '.*tmp' -and $sw2.ElapsedMilliseconds -lt 2000) { Start-Sleep -Milliseconds 20; $f = Get-ChildItem $dir | Where-Object { $_.Name -notlike '.*tmp' } | Select-Object -First 1; if (-not $f) { $f = Get-ChildItem $dir | Select-Object -First 1 } }
  Start-Sleep -Milliseconds 60
  $j = Get-Content $f.FullName -Raw | ConvertFrom-Json
  $ext = [math]::Round(($f.CreationTimeUtc - $p.StartTime.ToUniversalTime()).TotalMilliseconds)
  try { Stop-Process -Id $p.Id -Force } catch {}
  if ($i -eq 0) { Write-Output "priming run (not counted): ready_ms=$($j.ready_ms) outside_ms=$ext" }
  else { Write-Output "run ${i}: ready_ms=$($j.ready_ms) outside_ms=$ext"; $inside += [double]$j.ready_ms; $outside += [double]$ext }
  Start-Sleep -Milliseconds 400
}
Remove-Item -Recurse -Force $dir
function Median($a) { $s = $a | Sort-Object; if ($s.Count -eq 0) { return 'n/a' }; $m = [int][math]::Floor($s.Count / 2); if ($s.Count % 2) { $s[$m] } else { ($s[$m-1] + $s[$m]) / 2 } }
Write-Output ("runs: {0}  MEDIAN ready_ms (inside): {1}  MEDIAN outside_ms: {2}  min/max outside: {3}/{4}" -f $inside.Count, (Median $inside), (Median $outside), ($outside | Measure-Object -Minimum).Minimum, ($outside | Measure-Object -Maximum).Maximum)
