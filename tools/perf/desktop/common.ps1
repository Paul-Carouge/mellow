# Shared by the desktop measurement scripts (dot-sourced). Windows PowerShell 5.1.
#
# Safety: the scripts only ever start and drive `perf-*` profiles whose preferences point at a
# loopback instance, and only processes they started themselves (recorded in $PerfPidFolder).
# Input goes to the measured window with PostMessage: no focus change, no cursor move, so whoever
# uses the computer is never disturbed and no other Mellow window receives anything.

$ErrorActionPreference = 'Stop'
$script:PerfStateFolder = Join-Path $env:LOCALAPPDATA 'mellow-perf'
$script:PerfPidFolder = Join-Path $script:PerfStateFolder 'pids'
$script:LoopbackHosts = @('127.0.0.1', 'localhost', '[::1]', '::1')

function Assert-PerfProfile([string]$ProfileName, [string]$Instance = 'http://127.0.0.1:8080/') {
  if ($ProfileName -notmatch '^perf-[a-z0-9-]{1,11}$') {
    throw "refused: measurement profiles are named perf-<name> (16 characters at most)"
  }
  $uri = [Uri]$Instance
  if ($script:LoopbackHosts -notcontains $uri.Host.ToLowerInvariant()) { throw "refused: $Instance is not a loopback instance" }
  $folder = Join-Path $env:APPDATA "Mellow-$ProfileName"
  $preferences = Join-Path $folder 'preferences'
  if (-not (Test-Path -LiteralPath $preferences)) {
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    Set-Content -LiteralPath $preferences -Value "instance-address=$Instance" -Encoding ascii
    return
  }
  $line = Get-Content -LiteralPath $preferences | Where-Object { $_ -like 'instance-address=*' } | Select-Object -First 1
  if ($line) {
    $address = [Uri]$line.Substring('instance-address='.Length)
    if ($script:LoopbackHosts -notcontains $address.Host.ToLowerInvariant()) {
      throw "refused: profile $ProfileName points at $address, not a loopback instance"
    }
  }
}

function Register-PerfProcess([int]$ProcessId, [string]$ProfileName) {
  New-Item -ItemType Directory -Force -Path $script:PerfPidFolder | Out-Null
  Set-Content -LiteralPath (Join-Path $script:PerfPidFolder $ProcessId) -Value $ProfileName -Encoding ascii
}

# Stops unless the process was started by these scripts with a perf profile that still points at
# a loopback instance (the sign-in card's "Change" could have moved it).
function Assert-PerfProcess([int]$ProcessId) {
  $marker = Join-Path $script:PerfPidFolder $ProcessId
  if (-not (Test-Path -LiteralPath $marker)) { throw "refused: process $ProcessId was not started by tools/perf/desktop" }
  Assert-PerfProfile ((Get-Content -LiteralPath $marker -TotalCount 1).Trim())
}

function Stop-PerfProcess([int]$ProcessId) {
  Assert-PerfProcess $ProcessId
  Stop-Process -Id $ProcessId -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath (Join-Path $script:PerfPidFolder $ProcessId) -ErrorAction SilentlyContinue
}

# Starts the app with a perf profile; `-ProbeFile` turns the perf-probe build's recording on.
function Start-PerfApp([string]$Exe, [string]$ProfileName, [string]$ProbeFile) {
  Assert-PerfProfile $ProfileName
  $logs = Join-Path $script:PerfStateFolder 'logs'
  New-Item -ItemType Directory -Force -Path $logs | Out-Null
  $env:MELLOW_PROFILE = $ProfileName
  if ($ProbeFile) { $env:MELLOW_PERF_PROBE = $ProbeFile } else { Remove-Item Env:MELLOW_PERF_PROBE -ErrorAction SilentlyContinue }
  $process = Start-Process -FilePath $Exe -PassThru -WindowStyle Normal `
    -RedirectStandardError (Join-Path $logs "$ProfileName.err.log") -RedirectStandardOutput (Join-Path $logs "$ProfileName.out.log")
  Remove-Item Env:MELLOW_PERF_PROBE -ErrorAction SilentlyContinue
  Register-PerfProcess $process.Id $ProfileName
  return $process
}

if (-not ('PerfNative' -as [type])) {
  Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class PerfNative {
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int hh, uint f);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint c, uint t);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("kernel32.dll")] public static extern void GetSystemTimePreciseAsFileTime(out long t);
  [DllImport("kernel32.dll")] public static extern IntPtr OpenThread(uint access, bool inherit, uint id);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] public static extern int GetThreadDescription(IntPtr h, out IntPtr d);
  [DllImport("kernel32.dll")] public static extern IntPtr LocalFree(IntPtr p);
  [DllImport("ntdll.dll")] public static extern int NtQuerySystemInformation(int c, IntPtr b, int l, out int r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }

  // Unix milliseconds from the precise system clock, the clock the probe's "origin" line uses.
  public static double UnixMs() {
    long t; GetSystemTimePreciseAsFileTime(out t);
    return (t - 116444736000000000L) / 10000.0;
  }

  // The process's top-level windows (GPUI's main window has no title, so MainWindowHandle can stay 0).
  public static List<IntPtr> WindowsOf(uint target) {
    List<IntPtr> found = new List<IntPtr>();
    EnumWindows(delegate (IntPtr h, IntPtr l) { uint pid; GetWindowThreadProcessId(h, out pid); if (pid == target) { found.Add(h); } return true; }, IntPtr.Zero);
    return found;
  }

  public static string ThreadName(uint id) {
    IntPtr h = OpenThread(0x0800, false, id); // THREAD_QUERY_LIMITED_INFORMATION
    if (h == IntPtr.Zero) { return ""; }
    try {
      IntPtr d; if (GetThreadDescription(h, out d) < 0 || d == IntPtr.Zero) { return ""; }
      string name = Marshal.PtrToStringUni(d); LocalFree(d); return name;
    } finally { CloseHandle(h); }
  }

  // One process's counters from SystemProcessInformation (class 5): CPU cycles and times, memory,
  // and every thread's context switches (its wake-ups). x64 layouts: process 256 bytes, thread 80.
  public class ThreadSample { public uint Id; public long Kernel100ns; public long User100ns; public uint ContextSwitches; }
  public class ProcessSample {
    public long CycleTime; public long User100ns; public long Kernel100ns; public long WorkingSet; public long PrivateBytes;
    public long WorkingSetPrivate; public uint HardFaults; public uint PageFaults; public uint Handles; public List<ThreadSample> Threads = new List<ThreadSample>();
  }
  public static ProcessSample Sample(uint target) {
    int size = 1 << 20;
    while (true) {
      IntPtr buffer = Marshal.AllocHGlobal(size);
      try {
        int needed; int status = NtQuerySystemInformation(5, buffer, size, out needed);
        if (status == unchecked((int)0xC0000004)) { size = Math.Max(size * 2, needed + 65536); continue; }
        if (status != 0) { throw new InvalidOperationException("NtQuerySystemInformation " + status.ToString("X")); }
        long offset = 0;
        while (true) {
          IntPtr entry = new IntPtr(buffer.ToInt64() + offset);
          uint pid = (uint)Marshal.ReadInt64(entry, 80);
          if (pid == target) {
            ProcessSample s = new ProcessSample();
            int threads = Marshal.ReadInt32(entry, 4);
            s.WorkingSetPrivate = Marshal.ReadInt64(entry, 8);
            s.HardFaults = (uint)Marshal.ReadInt32(entry, 16);
            s.CycleTime = Marshal.ReadInt64(entry, 24);
            s.User100ns = Marshal.ReadInt64(entry, 40);
            s.Kernel100ns = Marshal.ReadInt64(entry, 48);
            s.Handles = (uint)Marshal.ReadInt32(entry, 96);
            s.PageFaults = (uint)Marshal.ReadInt32(entry, 128);
            s.WorkingSet = Marshal.ReadInt64(entry, 144);
            s.PrivateBytes = Marshal.ReadInt64(entry, 200);
            for (int i = 0; i < threads; i++) {
              IntPtr t = new IntPtr(entry.ToInt64() + 256 + i * 80);
              ThreadSample ts = new ThreadSample();
              ts.Kernel100ns = Marshal.ReadInt64(t, 0);
              ts.User100ns = Marshal.ReadInt64(t, 8);
              ts.Id = (uint)Marshal.ReadInt64(t, 48);
              ts.ContextSwitches = (uint)Marshal.ReadInt32(t, 64);
              s.Threads.Add(ts);
            }
            return s;
          }
          int next = Marshal.ReadInt32(entry, 0);
          if (next == 0) { return null; }
          offset += next;
        }
      } finally { Marshal.FreeHGlobal(buffer); }
    }
  }
}
"@
}
[PerfNative]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null

# The process's visible main window (the largest visible one: tray and helper windows are tiny or hidden).
function Get-PerfWindow([int]$ProcessId) {
  $best = [IntPtr]::Zero; $bestArea = 0; $minimized = [IntPtr]::Zero
  foreach ($h in [PerfNative]::WindowsOf([uint32]$ProcessId)) {
    if (-not [PerfNative]::IsWindowVisible($h)) { continue }
    # A minimized window has an empty client area.
    if ([PerfNative]::IsIconic($h)) { $minimized = $h; continue }
    $r = New-Object PerfNative+RECT
    [PerfNative]::GetClientRect($h, [ref]$r) | Out-Null
    $area = $r.R * $r.B
    if ($area -gt $bestArea) { $best = $h; $bestArea = $area }
  }
  if ($best -eq [IntPtr]::Zero) { return $minimized }
  return $best
}

function ConvertTo-LParam([int]$X, [int]$Y) { [IntPtr](($Y -shl 16) -bor ($X -band 0xFFFF)) }

# Where the scenarios click, in client pixels of an 1800 x 1200 window at 150 % scale (the layout
# of Mellow 0.60). Measure again with `input.ps1 <pid> shot` after a layout change.
$script:PerfSpots = @{
  SignInContinue = @(888, 866); SignInName = @(888, 698); SignInPassword = @(860, 824)
  BigChannel = @(200, 200); FirstSalonY = 274; SalonStep = 75; SalonX = 244
  UserSettings = @(436, 1122); EmojiButton = @(1690, 1122); ServerMenu = @(430, 112); DialogItem = @(290, 330) # Create channel
  MessageBody = @(1000, 920); Conversation = @(1100, 600); Composer = @(1000, 1122)
}

function Invoke-PerfInput([int]$ProcessId, [string]$Action, [hashtable]$Arguments = @{}) {
  & (Join-Path $PSScriptRoot 'input.ps1') -ProcessId $ProcessId -Action $Action @Arguments
}

# Signs a fresh window in as perf-viewer (release builds never keep a loopback session).
function Invoke-PerfSignIn([int]$ProcessId) {
  $s = $script:PerfSpots
  Invoke-PerfInput $ProcessId place @{ X = 1800; Y = 1200 }; Start-Sleep -Milliseconds 800
  Invoke-PerfInput $ProcessId click @{ X = $s.SignInContinue[0]; Y = $s.SignInContinue[1] }; Start-Sleep 2
  Invoke-PerfInput $ProcessId click @{ X = $s.SignInName[0]; Y = $s.SignInName[1] }
  Invoke-PerfInput $ProcessId type @{ Text = 'perf-viewer' }
  Invoke-PerfInput $ProcessId click @{ X = $s.SignInPassword[0]; Y = $s.SignInPassword[1] }
  Invoke-PerfInput $ProcessId type @{ Text = 'mellow-perf-password-1' }
  Invoke-PerfInput $ProcessId key @{ Key = 13 }; Start-Sleep 4
}

# The probe file while the app still writes it (ReadAllText refuses a file open for writing).
function Read-PerfSharedText([string]$Path) {
  $stream = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
  try { (New-Object IO.StreamReader $stream).ReadToEnd() } finally { $stream.Dispose() }
}

function Wait-PerfProbeMark([string]$ProbeFile, [string]$Mark, [int]$TimeoutSeconds = 30) {
  $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
  while ([DateTime]::UtcNow -lt $deadline) {
    if ((Test-Path -LiteralPath $ProbeFile) -and ((Read-PerfSharedText $ProbeFile).Contains("`"$Mark`""))) { return $true }
    Start-Sleep -Milliseconds 200
  }
  return $false
}
