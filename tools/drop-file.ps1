# Drops a file on a Gloss window the way a hand does from Explorer: a real OLE drag-and-drop.
# A small grey square appears on the window; the mouse is pressed on it, moved to the middle of the window and let go.
# The mouse pointer is driven for about two seconds, then put back. The window is held on top meanwhile and is not given the keyboard.
param([Parameter(Mandatory = $true)][int]$ProcessId, [Parameter(Mandatory = $true)][string]$File)
$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing @"
using System;
using System.Collections.Specialized;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
public static class GlossDrop {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    public static string Drop(IntPtr target, string file) {
        RECT r; GetWindowRect(target, out r);
        POINT was; GetCursorPos(out was);
        string result = "the mouse press did not reach the source square";
        var list = new StringCollection(); list.Add(file);
        var data = new DataObject(); data.SetFileDropList(list);
        var form = new Form { FormBorderStyle = FormBorderStyle.None, StartPosition = FormStartPosition.Manual, TopMost = true, ShowInTaskbar = false, Size = new Size(48, 48), Location = new Point(r.L + 60, r.T + 60), BackColor = Color.Gray };
        form.MouseDown += (s, e) => { result = "the window answered " + form.DoDragDrop(data, DragDropEffects.All); form.Close(); };
        form.Shown += (s, e) => {
            var hand = new Thread(() => {
                int sx = r.L + 84, sy = r.T + 84, cx = (r.L + r.R) / 2, cy = (r.T + r.B) / 2;
                Thread.Sleep(300);
                SetCursorPos(sx, sy);
                Thread.Sleep(100);
                mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
                for (int i = 1; i <= 12; i++) { Thread.Sleep(40); SetCursorPos(sx + (cx - sx) * i / 12, sy + (cy - sy) * i / 12); mouse_event(0x0001, 0, 0, 0, UIntPtr.Zero); }
                Thread.Sleep(350);
                mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
                // If nothing ended the drag, do not hang.
                Thread.Sleep(2500);
                try { form.BeginInvoke((Action)(() => form.Close())); } catch { }
            });
            hand.IsBackground = true; hand.Start();
        };
        const uint keep = 0x0001 | 0x0002 | 0x0010;
        SetWindowPos(target, (IntPtr)(-1), 0, 0, 0, 0, keep);
        try { Application.Run(form); } finally { mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero); SetWindowPos(target, (IntPtr)(-2), 0, 0, 0, 0, keep); SetCursorPos(was.X, was.Y); }
        return result;
    }
}
"@
$h = (Get-Process -Id $ProcessId).MainWindowHandle
if ($h -eq [IntPtr]::Zero) { throw "Process $ProcessId has no window" }
Write-Output ("dropped " + (Resolve-Path -LiteralPath $File).Path + ": " + [GlossDrop]::Drop($h, (Resolve-Path -LiteralPath $File).Path))
