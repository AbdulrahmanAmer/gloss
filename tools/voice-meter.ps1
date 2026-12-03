# Measures the sound one process sends to the default speakers, for some seconds.
# It reads the peak level of that process's own audio session, so other programs' sound does not count.
# Use: voice-meter.ps1 -ProcessId <id> -Seconds 4
param([Parameter(Mandatory = $true)][int]$ProcessId, [double]$Seconds = 4, [int]$EveryMs = 200)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace GlossMeter {
    [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class DeviceEnumerator { }
    [Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDeviceEnumerator {
        int EnumAudioEndpoints();
        [PreserveSig] int GetDefaultAudioEndpoint(int flow, int role, out IMMDevice device);
    }
    [Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IMMDevice {
        [PreserveSig] int Activate(ref Guid iid, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o);
    }
    [Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioSessionManager2 {
        int GetAudioSessionControl();
        int GetSimpleAudioVolume();
        [PreserveSig] int GetSessionEnumerator(out IAudioSessionEnumerator e);
    }
    [Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioSessionEnumerator {
        [PreserveSig] int GetCount(out int count);
        [PreserveSig] int GetSession(int index, out IAudioSessionControl2 session);
    }
    [Guid("BFB7FF88-7239-4FC9-8FA2-07C950BE9C6D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioSessionControl2 {
        int GetState(); int GetDisplayName(); int SetDisplayName(); int GetIconPath(); int SetIconPath();
        int GetGroupingParam(); int SetGroupingParam(); int RegisterAudioSessionNotification(); int UnregisterAudioSessionNotification();
        int GetSessionIdentifier(); int GetSessionInstanceIdentifier();
        [PreserveSig] int GetProcessId(out uint pid);
    }
    [Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAudioMeterInformation {
        [PreserveSig] int GetPeakValue(out float peak);
    }
    public static class Meter {
        // The loudest peak (0 to 1) of the process's audio sessions right now. -1: the process has no audio session.
        public static float Peak(uint pid) {
            IMMDeviceEnumerator en = (IMMDeviceEnumerator)(new DeviceEnumerator());
            IMMDevice dev;
            if (en.GetDefaultAudioEndpoint(0, 0, out dev) != 0) return -2;
            Guid iid = typeof(IAudioSessionManager2).GUID;
            object o;
            if (dev.Activate(ref iid, 23, IntPtr.Zero, out o) != 0) return -2;
            IAudioSessionEnumerator list;
            if (((IAudioSessionManager2)o).GetSessionEnumerator(out list) != 0) return -2;
            int n; list.GetCount(out n);
            float best = -1;
            for (int i = 0; i < n; i++) {
                IAudioSessionControl2 s;
                if (list.GetSession(i, out s) != 0) continue;
                uint p; s.GetProcessId(out p);
                if (p != pid) continue;
                float v; ((IAudioMeterInformation)s).GetPeakValue(out v);
                if (v > best) best = v;
            }
            return best;
        }
    }
}
'@
$end = (Get-Date).AddSeconds($Seconds)
$line = New-Object System.Collections.Generic.List[string]
$max = -1.0; $loud = 0; $n = 0
while ((Get-Date) -lt $end) {
    $v = [GlossMeter.Meter]::Peak([uint32]$ProcessId)
    $n++
    if ($v -gt $max) { $max = $v }
    if ($v -gt 0.01) { $loud++ }
    $line.Add($v.ToString('0.00', [Globalization.CultureInfo]::InvariantCulture))
    Start-Sleep -Milliseconds $EveryMs
}
Write-Output ("peaks   " + ($line -join ' '))
Write-Output ("samples $n   above 0.01: $loud   loudest: " + $max.ToString('0.000', [Globalization.CultureInfo]::InvariantCulture) + "   (-1 means the process has no audio session)")
