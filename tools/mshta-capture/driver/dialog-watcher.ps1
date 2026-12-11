# dialog-watcher.ps1 - auto-dismisses IE script-error dialogs during a
# capture (clicks Yes/continue, exactly what a human operator does) and logs
# every dismissal. Args: <log-path> <minutes-to-run> <mshta-pid>. Only a
# "Script Error" window BELONGING TO the mshta process the driver started
# is ever touched - a same-titled window from any other program is ignored.
param(
    [Parameter(Mandatory=$true)][string]$LogPath,
    [double]$Minutes = 20,
    [Parameter(Mandatory=$true)][int]$OwnerPid
)
$ErrorActionPreference = 'Continue'
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public class WinEnum {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int count);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr hWnd, EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hWnd, uint msg, IntPtr w, IntPtr l);
}
"@
$deadline = (Get-Date).AddMinutes($Minutes)
function Find-ScriptErrorWindows([int]$pid) {
    $hits = New-Object System.Collections.Generic.List[IntPtr]
    $cb = [WinEnum+EnumWindowsProc]{
        param($hWnd, $lParam)
        if (-not [WinEnum]::IsWindowVisible($hWnd)) { return $true }
        $sb = New-Object System.Text.StringBuilder 256
        [void][WinEnum]::GetWindowText($hWnd, $sb, 256)
        if ($sb.ToString() -eq 'Script Error') {
            $owner = 0
            [void][WinEnum]::GetWindowThreadProcessId($hWnd, [ref]$owner)
            if ($owner -eq $pid) { $hits.Add($hWnd) }
        }
        return $true
    }
    [void][WinEnum]::EnumWindows($cb, [IntPtr]::Zero)
    return $hits
}
function Click-YesButton([IntPtr]$parent) {
    $clicked = $false
    $cb = [WinEnum+EnumWindowsProc]{
        param($hWnd, $lParam)
        $sb = New-Object System.Text.StringBuilder 128
        [void][WinEnum]::GetWindowText($hWnd, $sb, 128)
        $title = $sb.ToString()
        if ($title -eq '&Yes' -or $title -eq 'Yes') {
            # BM_CLICK = 0x00F5
            [void][WinEnum]::SendMessage($hWnd, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)
            $script:clickedYes = $true
        }
        return $true
    }
    $script:clickedYes = $false
    [void][WinEnum]::EnumChildWindows($parent, $cb, [IntPtr]::Zero)
    return $script:clickedYes
}
while ((Get-Date) -lt $deadline) {
    foreach ($hwnd in @(Find-ScriptErrorWindows $OwnerPid)) {
        Start-Sleep -Milliseconds 300
        $yes = Click-YesButton $hwnd
        $stamp = Get-Date -Format o
        if ($yes) {
            Add-Content -LiteralPath $LogPath -Value "$stamp dismissed script-error dialog of mshta pid $OwnerPid (Yes clicked)"
        } else {
            Add-Content -LiteralPath $LogPath -Value "$stamp script-error dialog of mshta pid $OwnerPid found but no Yes button; left alone"
        }
        Start-Sleep -Milliseconds 500
    }
    Start-Sleep -Milliseconds 700
}
