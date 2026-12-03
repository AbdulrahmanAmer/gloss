# Opens each file the way a double-click does (the shell's "open" verb), lists the Gloss windows that came up,
# takes a picture of each Gloss window from the window itself (never of the whole screen), then closes what it opened.
# -Shot is a path without ".png": the pictures are <Shot>-1.png, <Shot>-2.png, ...
param([Parameter(Mandatory = $true)][string[]]$Files, [string]$Shot, [int]$WaitMs = 3000)
$ErrorActionPreference = 'Stop'
# With powershell -File, a list arrives as one string. Several files can be given with | between them.
$Files = @($Files | ForEach-Object { $_ -split '\|' } | ForEach-Object { $_.Replace('/', '\') })
Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class GlossList {
    delegate bool Cb(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(Cb cb, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    // Saves the window's own picture and says how large the window is, in real pixels.
    public static string Grab(long handle, string path) {
        var h = new IntPtr(handle);
        RECT r; GetWindowRect(h, out r);
        int w = r.R - r.L, hh = r.B - r.T;
        using (var bmp = new Bitmap(w, hh)) {
            using (var g = Graphics.FromImage(bmp)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
            bmp.Save(path, ImageFormat.Png);
        }
        return w + " x " + hh + " pixels";
    }
    public static List<string> All() {
        var found = new List<string>();
        EnumWindows((h, l) => {
            if (!IsWindowVisible(h)) return true;
            var sb = new StringBuilder(512);
            GetWindowText(h, sb, 512);
            var t = sb.ToString();
            if (t.EndsWith("Gloss")) { uint pid; GetWindowThreadProcessId(h, out pid); found.Add(pid + "|" + t + "|" + h.ToInt64()); }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@
[GlossList]::SetProcessDPIAware() | Out-Null
$before = @(Get-Process gloss -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
foreach ($f in $Files) {
    Write-Output "open (shell verb): $f"
    Start-Process -FilePath $f
    Start-Sleep -Milliseconds $WaitMs
}
$mine = @(Get-Process gloss -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id })
foreach ($p in $mine) { Write-Output ("process " + $p.Id + "  " + $p.Path) }
$n = 0
foreach ($w in [GlossList]::All()) {
    $part = $w -split '\|'
    if ($mine.Id -notcontains [int]$part[0]) { continue }
    $n++
    Write-Output ("window  " + $part[0] + "|" + $part[1])
    if ($Shot) {
        $png = "$Shot-$n.png"
        Write-Output ("shot    " + $png + "  " + [GlossList]::Grab([long]$part[2], $png))
    }
}
$mine | Stop-Process -Force
Start-Sleep -Milliseconds 500
Write-Output ("gloss processes left from this run: " + @(Get-Process gloss -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id }).Count)
