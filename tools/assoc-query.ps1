# Prints what Windows will run for a file type, for this user. Read only.
param([string[]]$Ext = @('.md', '.markdown'))
$ErrorActionPreference = 'Stop'
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class GlossAssoc {
    [DllImport("Shlwapi.dll", CharSet = CharSet.Unicode)]
    static extern uint AssocQueryString(uint flags, int str, string assoc, string extra, StringBuilder o, ref uint n);
    public static string Q(string ext, int what) {
        uint n = 1024;
        var sb = new StringBuilder((int)n);
        uint hr = AssocQueryString(0, what, ext, null, sb, ref n);
        return hr == 0 ? sb.ToString() : ("(none, hr=0x" + hr.ToString("X") + ")");
    }
}
"@
foreach ($e in $Ext) {
    Write-Output "== $e =="
    Write-Output ("AssocQueryString PROGID      : " + [GlossAssoc]::Q($e, 20))
    Write-Output ("AssocQueryString EXECUTABLE  : " + [GlossAssoc]::Q($e, 2))
    Write-Output ("AssocQueryString COMMAND     : " + [GlossAssoc]::Q($e, 1))
    Write-Output ("AssocQueryString FRIENDLYAPP : " + [GlossAssoc]::Q($e, 4))
    $uc = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$e\UserChoice"
    if (Test-Path $uc) {
        $p = Get-ItemProperty $uc
        Write-Output ("UserChoice ProgId            : " + $p.ProgId)
        Write-Output ("UserChoice Hash              : " + $p.Hash)
    } else {
        Write-Output "UserChoice                   : (no key)"
    }
    $cl = "HKCU:\Software\Classes\$e"
    if (Test-Path $cl) {
        Write-Output ("HKCU Classes default         : " + (Get-Item $cl).GetValue(''))
    } else {
        Write-Output "HKCU Classes                 : (no key)"
    }
}
