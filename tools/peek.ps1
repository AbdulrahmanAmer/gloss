# Drives a Gloss window WITHOUT taking the keyboard or coming to the front: keys are posted to the window,
# and the picture is taken from the window itself (PrintWindow), so it works behind other windows.
#   -Steps "wait:<ms>||key:<F1..F12|ESC|ENTER>||click:<x>,<y>||text:<words>||wheel:<x>,<y>,<notches, minus is down>||delete:<file>||chord:<CTRL+B | ALT+DOWN | SHIFT+F7 ...>||append:<file>|<line to add on disk>||close:<anything> (asks the window to close)||dcancel:<anything>||dshot:<png of the save/open window>||dsave:<file name to give that window>||drag:<x1>,<y1>,<x2>,<y2>||size:<width>,<height>||timed:<label>|<one step>||shot:<png>"   (|| between steps)
#   click takes window pixels, as in a shot of this window.
#   -Keep leaves the program open and prints its process id; -Attach <id> goes on with that same window.
param([Parameter(Mandatory = $true)][string]$Exe, [string]$File, [string[]]$Steps = @(), [switch]$Keep, [int]$Attach = 0, [string]$Line)
$ErrorActionPreference = 'Stop'
$Steps = @($Steps | ForEach-Object { $_ -split '\|\|' })
Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Text;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class GlossPeek {
    public struct RECT { public int L, T, R, B; }
    delegate bool Cb(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(Cb cb, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    public static IntPtr Find(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p != pid || !IsWindowVisible(h)) return true;
            var sb = new StringBuilder(512); GetWindowText(h, sb, 512);
            if (sb.ToString().EndsWith("Gloss")) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, Cb cb, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, string l);
    static string Class(IntPtr h) { var sb = new StringBuilder(256); GetClassName(h, sb, 256); return sb.ToString(); }
    // The Windows "save as" or "open" window that belongs to the program, if one is up.
    public static IntPtr Dialog(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && IsWindowVisible(h) && Class(h) == "#32770") { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool GetKeyboardState(byte[] s);
    [DllImport("user32.dll")] static extern bool SetKeyboardState(byte[] s);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint kind);
    // A key with Ctrl, Shift or Alt held, without touching the real keyboard: the held keys are written
    // into the key table of the window's own thread, then the key is posted.
    public static void Chord(IntPtr h, int[] mods, int vk, bool extended) {
        uint pid; uint tid = GetWindowThreadProcessId(h, out pid);
        uint me = GetCurrentThreadId();
        AttachThreadInput(me, tid, true);
        var was = new byte[256]; GetKeyboardState(was);
        var held = (byte[])was.Clone();
        bool alt = false;
        foreach (int m in mods) { held[m] = 0x80; if (m == 0x12) { alt = true; held[0xA4] = 0x80; } if (m == 0x11) held[0xA2] = 0x80; if (m == 0x10) held[0xA0] = 0x80; }
        SetKeyboardState(held);
        long sc = MapVirtualKey((uint)vk, 0);
        long down = 1 | (sc << 16) | (extended ? 1L << 24 : 0) | (alt ? 1L << 29 : 0);
        PostMessage(h, alt ? 0x0104u : 0x0100u, (IntPtr)vk, (IntPtr)down);
        System.Threading.Thread.Sleep(200);
        PostMessage(h, alt ? 0x0105u : 0x0101u, (IntPtr)vk, (IntPtr)(down | (3L << 30)));
        System.Threading.Thread.Sleep(150);
        SetKeyboardState(was);
        AttachThreadInput(me, tid, false);
    }
    public static string Windows(uint pid) {
        var sb = new StringBuilder();
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            bool mine = p == pid, dlg = Class(h) == "#32770" && IsWindowVisible(h);
            if (mine || dlg) sb.AppendLine("  pid " + p + (mine ? " (this program)" : "") + " visible " + IsWindowVisible(h) + " class " + Class(h) + " title " + Title(h));
            return true;
        }, IntPtr.Zero);
        return sb.ToString();
    }
    public static string Title(IntPtr h) { var sb = new StringBuilder(512); GetWindowText(h, sb, 512); return sb.ToString(); }
    // Writes the file name into the dialog and presses its default button (Save or Open).
    public static bool Answer(IntPtr dlg, string path) {
        IntPtr edit = IntPtr.Zero;
        EnumChildWindows(dlg, (h, l) => {
            // The file-name box: an Edit inside a ComboBox that is not part of the address bar or the search box.
            if (Class(h) != "Edit" || Class(GetParent(h)) != "ComboBox") return true;
            for (IntPtr up = GetParent(h); up != IntPtr.Zero && up != dlg; up = GetParent(up)) { string c = Class(up); if (c == "Address Band Root" || c == "UniversalSearchBand" || c == "Search Box") return true; }
            edit = h; return false;
        }, IntPtr.Zero);
        if (edit == IntPtr.Zero) return false;
        SendMessage(edit, 0x000C, IntPtr.Zero, path);
        PostMessage(dlg, 0x0111, (IntPtr)1, GetDlgItem(dlg, 1));
        return true;
    }
    public static void Place(IntPtr h, int x, int y, int w, int hh) { SetWindowPos(h, IntPtr.Zero, x, y, w, hh, 0x0010 | 0x0004); }
    public static string Grab(IntPtr h, string path) {
        RECT r; GetWindowRect(h, out r);
        int w = r.R - r.L, hh = r.B - r.T;
        using (var bmp = new Bitmap(w, hh)) {
            using (var g = Graphics.FromImage(bmp)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
            bmp.Save(path, ImageFormat.Png);
        }
        return w + " x " + hh;
    }
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    // The window's size as this tool sees it and in real pixels, and its scale.
    public static string Dpi(IntPtr h) {
        RECT a; GetWindowRect(h, out a);
        int tw = GetSystemMetrics(0), th = GetSystemMetrics(1);
        IntPtr old = SetThreadDpiAwarenessContext((IntPtr)(-4));
        RECT b; GetWindowRect(h, out b);
        int sw = GetSystemMetrics(0), sh = GetSystemMetrics(1);
        SetThreadDpiAwarenessContext(old);
        return "window dpi " + GetDpiForWindow(h) + "; window as this tool sees it " + (a.R - a.L) + " x " + (a.B - a.T) + ", in real pixels " + (b.R - b.L) + " x " + (b.B - b.T) + "; screen as this tool sees it " + tw + " x " + th + ", in real pixels " + sw + " x " + sh;
    }
    // A number that changes when the picture of the window changes (every third pixel, below the title bar).
    public static long Hash(IntPtr h) {
        RECT r; GetWindowRect(h, out r);
        int w = r.R - r.L, hh = r.B - r.T; long sum = 17;
        using (var bmp = new Bitmap(w, hh, PixelFormat.Format32bppArgb)) {
            using (var g = Graphics.FromImage(bmp)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
            var d = bmp.LockBits(new Rectangle(0, 0, w, hh), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var buf = new int[w];
            for (int y = 60; y < hh; y += 3) { Marshal.Copy(IntPtr.Add(d.Scan0, y * d.Stride), buf, 0, w); for (int x = 0; x < w; x += 3) sum = unchecked(sum * 31 + buf[x]); }
            bmp.UnlockBits(d);
        }
        return sum;
    }
    [DllImport("user32.dll")] static extern bool ScreenToClient(IntPtr h, ref POINT p);
    public struct POINT { public int X, Y; }
    public static void Click(IntPtr h, int wx, int wy) {
        RECT r; GetWindowRect(h, out r);
        var p = new POINT { X = r.L + wx, Y = r.T + wy };
        ScreenToClient(h, ref p);
        IntPtr l = (IntPtr)((p.Y << 16) | (p.X & 0xFFFF));
        PostMessage(h, 0x0200, IntPtr.Zero, l);
        PostMessage(h, 0x0201, (IntPtr)1, l);
        PostMessage(h, 0x0202, IntPtr.Zero, l);
    }
    public static void Wheel(IntPtr h, int wx, int wy, int notches) {
        RECT r; GetWindowRect(h, out r);
        var p = new POINT { X = r.L + wx, Y = r.T + wy };
        IntPtr screen = (IntPtr)((p.Y << 16) | (p.X & 0xFFFF));
        ScreenToClient(h, ref p);
        PostMessage(h, 0x0200, IntPtr.Zero, (IntPtr)((p.Y << 16) | (p.X & 0xFFFF)));
        PostMessage(h, 0x020A, (IntPtr)((long)(notches * 120) << 16), screen);
    }
    public static void Drag(IntPtr h, int x1, int y1, int x2, int y2) {
        RECT r; GetWindowRect(h, out r);
        PostMessage(h, 0x0200, IntPtr.Zero, At(h, r, x1, y1));
        System.Threading.Thread.Sleep(120);
        PostMessage(h, 0x0201, (IntPtr)1, At(h, r, x1, y1));
        for (int i = 1; i <= 8; i++) { System.Threading.Thread.Sleep(40); PostMessage(h, 0x0200, (IntPtr)1, At(h, r, x1 + (x2 - x1) * i / 8, y1 + (y2 - y1) * i / 8)); }
        System.Threading.Thread.Sleep(120);
        PostMessage(h, 0x0202, IntPtr.Zero, At(h, r, x2, y2));
    }
    static IntPtr At(IntPtr h, RECT r, int wx, int wy) {
        var p = new POINT { X = r.L + wx, Y = r.T + wy };
        ScreenToClient(h, ref p);
        return (IntPtr)((p.Y << 16) | (p.X & 0xFFFF));
    }
    public static void Type(IntPtr h, string s) { foreach (char c in s) PostMessage(h, 0x0102, (IntPtr)c, (IntPtr)1); }
    public static void Key(IntPtr h, int vk) {
        PostMessage(h, 0x0100, (IntPtr)vk, (IntPtr)1);
        PostMessage(h, 0x0101, (IntPtr)vk, unchecked((IntPtr)(long)0xC0000001));
    }
}
"@
[GlossPeek]::SetProcessDPIAware() | Out-Null
$vk = @{ ESC = 0x1B; ENTER = 0x0D }
1..12 | ForEach-Object { $vk["F$_"] = 0x6F + $_ }
$vk += @{ LEFT = 0x25; UP = 0x26; RIGHT = 0x27; DOWN = 0x28; '=' = 0xBB; '-' = 0xBD; '.' = 0xBE }
$vk += @{ '[' = 0xDB; ']' = 0xDD; END = 0x23; HOME = 0x24; PGUP = 0x21; PGDN = 0x22 }
$modvk = @{ CTRL = 0x11; SHIFT = 0x10; ALT = 0x12 }
$a = @()
if ($Line) { $a += @('--line', $Line) }
if ($File) { $a += ('"' + $File.Replace('/', '\') + '"') }
$p = if ($Attach) { Get-Process -Id $Attach } elseif ($a.Count) { Start-Process -FilePath $Exe -ArgumentList $a -PassThru } else { Start-Process -FilePath $Exe -PassThru }
$h = [IntPtr]::Zero
foreach ($i in 1..60) { Start-Sleep -Milliseconds 100; $h = [GlossPeek]::Find([uint32]$p.Id); if ($h -ne [IntPtr]::Zero) { break } }
if ($h -eq [IntPtr]::Zero) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; throw 'No Gloss window came up' }
if (-not $Attach) { [GlossPeek]::Place($h, 40, 30, 1560, 1000) }
function Step([string]$s) {
    $i = $s.IndexOf(':'); $kind = $s.Substring(0, $i); $arg = $s.Substring($i + 1)
    switch ($kind) {
        'dpi' { Write-Output ([GlossPeek]::Dpi($h)) }
        'size' { $v = $arg -split ','; [GlossPeek]::Place($h, 40, 30, [int]$v[0], [int]$v[1]) }
        'timed' {
            # timed:<label>|<step>  does the step and says how long the window took to show a new picture, and to come to rest.
            $v = $arg -split '\|', 2
            $sw = [Diagnostics.Stopwatch]::StartNew(); $h0 = [GlossPeek]::Hash($h); $cost = $sw.ElapsedMilliseconds
            $sw.Restart(); Step $v[1]
            $first = -1; $lastChange = -1; $last = $h0; $same = 0
            while ($sw.ElapsedMilliseconds -lt 4000) {
                $now = [GlossPeek]::Hash($h); $t = $sw.ElapsedMilliseconds
                if ($now -ne $last) { if ($first -lt 0) { $first = $t }; $last = $now; $lastChange = $t; $same = 0 }
                elseif ($first -ge 0) { $same++; if ($same -ge 4) { break } }
            }
            Write-Output ("timed " + $v[0] + ": first new picture after " + $first + " ms, at rest after " + $lastChange + " ms (taking one picture costs " + $cost + " ms)")
        }
        'wait' { Start-Sleep -Milliseconds ([int]$arg) }
        'key' { if (-not $vk.ContainsKey($arg)) { throw "Unknown key $arg" }; [GlossPeek]::Key($h, $vk[$arg]) }
        'click' { $xy = $arg -split ','; [GlossPeek]::Click($h, [int]$xy[0], [int]$xy[1]) }
        'text' { [GlossPeek]::Type($h, $arg) }
        'delete' { Remove-Item -LiteralPath $arg -Force }
        'drag' { $v = $arg -split ','; [GlossPeek]::Drag($h, [int]$v[0], [int]$v[1], [int]$v[2], [int]$v[3]) }
        'wheel' { $v = $arg -split ','; [GlossPeek]::Wheel($h, [int]$v[0], [int]$v[1], [int]$v[2]) }
        'shot' { Write-Output ("shot: " + $arg + " (" + [GlossPeek]::Grab($h, $arg.Replace('/', '\')) + ")") }
        'dshot' { $d = [GlossPeek]::Dialog([uint32]$p.Id); if ($d -eq [IntPtr]::Zero) { throw 'No dialog window is up' }; Write-Output ("dialog: " + [GlossPeek]::Title($d)); Write-Output ("shot: " + $arg + " (" + [GlossPeek]::Grab($d, $arg.Replace('/', '\')) + ")") }
        'dsave' { $d = [GlossPeek]::Dialog([uint32]$p.Id); if ($d -eq [IntPtr]::Zero) { throw 'No dialog window is up' }; Write-Output ("dialog: " + [GlossPeek]::Title($d) + " answered: " + [GlossPeek]::Answer($d, $arg.Replace('/', '\'))) }
        'chord' {
            $parts = @($arg -split '\+(?=.)'); $k = $parts[-1]
            $m = @($parts[0..($parts.Count - 2)] | ForEach-Object { if (-not $modvk.ContainsKey($_)) { throw "Unknown held key $_" }; $modvk[$_] })
            $code = if ($vk.ContainsKey($k)) { $vk[$k] } elseif ($k.Length -eq 1) { [int][char]($k.ToUpper()) } else { throw "Unknown key $k" }
            [GlossPeek]::Chord($h, [int[]]$m, $code, (@('LEFT', 'UP', 'RIGHT', 'DOWN', 'END', 'HOME', 'PGUP', 'PGDN') -contains $k))
        }
        'append' { $v = $arg -split '\|', 2; Add-Content -LiteralPath $v[0] -Value $v[1] }
        'close' { [GlossPeek]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
        'dcancel' { $d = [GlossPeek]::Dialog([uint32]$p.Id); if ($d -eq [IntPtr]::Zero) { throw 'No dialog window is up' }; Write-Output ("dialog: " + [GlossPeek]::Title($d) + " cancelled"); [GlossPeek]::PostMessage($d, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null }
        'wins' { Write-Output ("windows:`n" + [GlossPeek]::Windows([uint32]$p.Id)) }
        default { throw "Unknown step $s" }
    }
}
try {
foreach ($s in $Steps) { Step $s }
Write-Output ("alive at the end: " + (-not $p.HasExited))
} finally {
if (-not $Keep) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; Write-Output 'closed' } else { Write-Output ("kept open: process " + $p.Id) }
}
