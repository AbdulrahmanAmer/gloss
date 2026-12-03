# Drives the real Gloss window: starts it on a file, sends keys, takes screenshots, then closes it.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools/drive.ps1 -Exe <gloss.exe> -File <file.md> -Steps "wait:1500","keys:^f","text:word","shot:C:\out\a.png" [-Keep]
# Steps: wait:<ms>  keys:<SendKeys string>  text:<literal text>  shot:<png path>  click:<x>,<y> (window points from its top left)
param([Parameter(Mandatory)][string]$Exe, [string]$File = '', [string[]]$Steps = @(), [switch]$Keep)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public class GlossWin {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool repaint);
  public struct RECT { public int L, T, R, B; }
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  // The visible top window of this process whose title ends with "Gloss".
  public static IntPtr Find(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h)) {
        var sb = new System.Text.StringBuilder(512); GetWindowText(h, sb, 512);
        if (sb.ToString().EndsWith("Gloss")) { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
Add-Type -AssemblyName System.Drawing
[GlossWin]::SetProcessDPIAware() | Out-Null
$back = [GlossWin]::GetForegroundWindow()
# A picture of the Gloss window only, so nothing else on the screen gets into a proof file.
function Shot($path) {
  $r = New-Object GlossWin+RECT; [GlossWin]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.R - $r.L; $ht = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap $w, $ht
  $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size); $g.Dispose()
  $dir = Split-Path -Parent $path; if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
  Write-Output "shot: $path ($w x $ht)"
}
if ($File) { $p = Start-Process -FilePath $Exe -ArgumentList ('"' + $File + '"') -PassThru } else { $p = Start-Process -FilePath $Exe -PassThru }
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 100 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $h = [GlossWin]::Find([uint32]$p.Id) }
if ($h -eq [IntPtr]::Zero) { Write-Output 'NO WINDOW in 10 s'; try { Stop-Process -Id $p.Id -Force } catch {}; exit 1 }
[GlossWin]::MoveWindow($h, 40, 30, 1560, 1000, $true) | Out-Null
$script:lost = $false
# Brings Gloss to the front. If Windows refuses, no more keys or clicks are sent: they would land in another program.
function Front {
  if ($script:lost) { return $false }
  if ([GlossWin]::GetForegroundWindow() -eq $h) { return $true }
  # An Alt tap lets this process move the foreground (Windows refuses SetForegroundWindow otherwise).
  [GlossWin]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [GlossWin]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
  [GlossWin]::SetForegroundWindow($h) | Out-Null; Start-Sleep -Milliseconds 300
  if ([GlossWin]::GetForegroundWindow() -ne $h) { Write-Output 'FAIL: the Gloss window did not come to the front; no more keys are sent'; $script:lost = $true; return $false }
  return $true
}
foreach ($s in $Steps) {
  $kind, $arg = $s -split ':', 2
  switch ($kind) {
    'wait'  { Start-Sleep -Milliseconds ([int]$arg) }
    'keys'  { if (Front) { [System.Windows.Forms.SendKeys]::SendWait($arg); Start-Sleep -Milliseconds 350 } }
    'text'  { if (Front) { [System.Windows.Forms.SendKeys]::SendWait(($arg -replace '([+^%~(){}\[\]])', '{$1}')); Start-Sleep -Milliseconds 350 } }
    'click' { if (-not (Front)) { continue }; $xy = $arg -split ','; $r = New-Object GlossWin+RECT; [GlossWin]::GetWindowRect($h, [ref]$r) | Out-Null
              [GlossWin]::SetCursorPos($r.L + [int]$xy[0], $r.T + [int]$xy[1]) | Out-Null; Start-Sleep -Milliseconds 120
              [GlossWin]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [GlossWin]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 350 }
    'shot'  { Front | Out-Null; Start-Sleep -Milliseconds 150; Shot $arg }
    default { Write-Output "unknown step: $s" }
  }
}
$p.Refresh()
Write-Output ("alive at the end: {0}" -f (-not $p.HasExited))
if (-not $Keep) { try { Stop-Process -Id $p.Id -Force } catch {} ; Write-Output 'closed' }
if ($back -ne [IntPtr]::Zero) { [GlossWin]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero); [GlossWin]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero); [GlossWin]::SetForegroundWindow($back) | Out-Null }
