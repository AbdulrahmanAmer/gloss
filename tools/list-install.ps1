# Lists the installed files and the Start menu entry. Read only.
$lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Gloss.lnk'
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
Write-Output ("start menu entry : " + $lnk + "  exists=" + (Test-Path $lnk))
Write-Output ("  opens          : " + $s.TargetPath)
Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Programs\Gloss') | ForEach-Object { Write-Output ("installed        : " + $_.FullName + "  " + $_.Length + " bytes  " + $_.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss')) }
