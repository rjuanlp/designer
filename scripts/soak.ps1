# Uses the application for a while as a person would, only faster: draws, moves,
# writes, undoes, zooms, changes mode and theme, resizes and minimizes. Reports
# whether it is still running, what it wrote to its log, how its memory and
# handles changed, and how long its window took to answer.
#
# The same seed does the same things, so that two builds can be compared. It
# works in the background, with messages, on a data folder of its own; it does
# not use the clipboard or the pointer.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\soak.ps1 -Minutes 1
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\designer.exe'),
    [double]$Minutes = 1,
    [int]$Seed = 1,
    # How much private memory may grow from the start to the end, in MB.
    [int]$Growth = 60,
    # Where to leave a picture of the window at the end.
    [string]$Picture
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing;
using System.Runtime.InteropServices; using System.Threading;
public class Soak {
    [DllImport("user32")] static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32")] static extern IntPtr SendMessageTimeout(IntPtr window, uint message, IntPtr w, IntPtr l, uint flags, uint wait, out IntPtr result);
    [DllImport("user32")] static extern bool MoveWindow(IntPtr window, int x, int y, int width, int height, bool draw);
    [DllImport("user32")] static extern bool ShowWindow(IntPtr window, int how);
    [DllImport("user32")] static extern uint MapVirtualKey(uint key, uint how);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window, IntPtr process);
    [DllImport("kernel32")] static extern uint GetCurrentThreadId();
    [DllImport("user32")] static extern bool AttachThreadInput(uint from, uint to, bool attach);
    [DllImport("user32")] static extern bool GetKeyboardState(byte[] keys);
    [DllImport("user32")] static extern bool SetKeyboardState(byte[] keys);
    [DllImport("user32")] static extern bool PrintWindow(IntPtr window, IntPtr to, uint how);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr window, out Area area);
    [DllImport("user32")] static extern bool ClientToScreen(IntPtr window, ref Spot spot);
    [DllImport("user32")] static extern uint GetGuiResources(IntPtr process, uint kind);
    delegate bool Each(IntPtr window, IntPtr with);
    [DllImport("user32")] static extern bool EnumWindows(Each each, IntPtr with);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32")] static extern int GetWindowTextLength(IntPtr window);
    [DllImport("user32", EntryPoint = "GetWindowThreadProcessId")] static extern uint OwnerOf(IntPtr window, out uint process);
    /// The window with a title. The program has another one that nobody sees,
    /// and .NET may take it for the main one.
    public static IntPtr Find(int process) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, with) => {
            uint owner; OwnerOf(window, out owner);
            if (owner != process || !IsWindowVisible(window) || GetWindowTextLength(window) == 0) return true;
            found = window; return false;
        }, IntPtr.Zero);
        return found;
    }
    [StructLayout(LayoutKind.Sequential)] struct Area { public int left, top, right, bottom; }
    [StructLayout(LayoutKind.Sequential)] struct Spot { public int x, y; }

    readonly IntPtr window; readonly Random random; readonly Process process;
    public readonly List<double> Answers = new List<double>();
    /// Seconds, private MB, handles, graphic objects.
    public readonly List<double[]> Samples = new List<double[]>();
    public int Actions, Cycles; public bool Hung;
    readonly Stopwatch clock = Stopwatch.StartNew(); double next;

    public Soak(Process process, IntPtr window, int seed) { this.process = process; this.window = window; random = new Random(seed); }

    bool Alive() { return !Hung && !process.HasExited; }
    // The window answers once it did what it had to do.
    void Done() {
        Actions++;
        var watch = Stopwatch.StartNew(); IntPtr result;
        if (SendMessageTimeout(window, 0, IntPtr.Zero, IntPtr.Zero, 2, 20000, out result) == IntPtr.Zero && !process.HasExited) Hung = true;
        Answers.Add(watch.Elapsed.TotalMilliseconds);
        if (clock.Elapsed.TotalSeconds >= next && !process.HasExited) {
            next = clock.Elapsed.TotalSeconds + 2; process.Refresh();
            Samples.Add(new double[] { clock.Elapsed.TotalSeconds, process.PrivateMemorySize64 / 1048576.0, process.HandleCount, GetGuiResources(process.Handle, 0) + GetGuiResources(process.Handle, 1) });
        }
        Thread.Sleep(12);
    }
    void Mouse(uint message, int w, int x, int y) { PostMessage(window, message, (IntPtr)w, (IntPtr)((y << 16) | (x & 0xffff))); }
    void Click(int x, int y) { Mouse(0x200, 0, x, y); Mouse(0x201, 1, x, y); Mouse(0x202, 0, x, y); Done(); }
    void Drag(int x, int y, int toX, int toY) {
        Mouse(0x200, 0, x, y); Mouse(0x201, 1, x, y);
        for (int i = 1; i <= 8; i++) { Mouse(0x200, 1, x + (toX - x) * i / 8, y + (toY - y) * i / 8); Done(); }
        Mouse(0x202, 0, toX, toY); Done();
    }
    void Wheel(int x, int y, int by) {
        var spot = new Spot { x = x, y = y }; ClientToScreen(window, ref spot);
        Mouse(0x200, 0, x, y); PostMessage(window, 0x20A, (IntPtr)(by << 16), (IntPtr)((spot.y << 16) | (spot.x & 0xffff))); Done();
    }
    void Key(uint key) {
        long scan = (long)MapVirtualKey(key, 0) << 16;
        PostMessage(window, 0x100, (IntPtr)key, (IntPtr)(scan | 1)); Thread.Sleep(12);
        PostMessage(window, 0x101, (IntPtr)key, (IntPtr)(scan + 0xC0000001L)); Done();
    }
    void Control(uint key, int times) {
        uint there = GetWindowThreadProcessId(window, IntPtr.Zero), here = GetCurrentThreadId();
        if (!AttachThreadInput(here, there, true)) return;
        var keys = new byte[256]; GetKeyboardState(keys);
        keys[16] = 0; keys[17] = 0x80; SetKeyboardState(keys);
        try { for (int i = 0; i < times && Alive(); i++) Key(key); }
        finally { keys[17] = 0; SetKeyboardState(keys); AttachThreadInput(here, there, false); }
    }
    int Between(int from, int to) { return random.Next(from, to); }
    void Size(int width, int height) { MoveWindow(window, 60, 60, width, height, true); Done(); }

    public void Run(double seconds) {
        // Modes and tools of the window at 1440 by 900.
        int[] modes = { 1275, 1369, 1185 }; int[] tools = { 682, 718, 646 };
        while (Alive() && clock.Elapsed.TotalSeconds < seconds) {
            Cycles++;
            Size(1456, 939); Thread.Sleep(60);
            for (int i = 0; i < 4 && Alive(); i++) {
                Click(tools[Between(0, 3)], 862);
                int x = Between(330, 900), y = Between(120, 600);
                Drag(x, y, x + Between(20, 200), y + Between(20, 180));
            }
            Click(754, 862); Click(Between(400, 900), Between(150, 600));
            for (int i = 0; i < 8 && Alive(); i++) Key((uint)Between(65, 91));
            Key(27); Key(27); Click(610, 862);
            for (int i = 0; i < 3 && Alive(); i++) Drag(Between(330, 1000), Between(120, 650), Between(330, 1000), Between(120, 650));
            Control(0x44, 3);
            Control(0x5A, Between(3, 9)); Control(0x59, 2);
            for (int i = 0; i < 6 && Alive(); i++) Wheel(700, 400, Between(0, 2) == 0 ? 120 : -120);
            for (int i = 0; i < 4 && Alive(); i++) Wheel(120, 500, i < 2 ? -120 : 120);
            foreach (int mode in modes) { Click(mode, 24); Done(); }
            for (int i = 0; i < 5 && Alive(); i++) Size(Between(1000, 1700), Between(640, 1000));
            Size(1456, 939); Thread.Sleep(60);
            if (Cycles % 4 == 0) { ShowWindow(window, 6); Thread.Sleep(150); Done(); ShowWindow(window, 4); Thread.Sleep(150); Done(); }
            // What was drawn goes away, or every cycle would be slower.
            Key(27); Control(0x41, 1); Key(0x2E); Control(0x30, 1);
        }
    }
    public void Save(string file) {
        Area area; GetWindowRect(window, out area);
        using (var picture = new Bitmap(area.right - area.left, area.bottom - area.top)) {
            using (var to = Graphics.FromImage(picture)) { var handle = to.GetHdc(); PrintWindow(window, handle, 2); to.ReleaseHdc(handle); }
            picture.Save(file);
        }
    }
}
'@
function Get-Rank([double[]]$Values, [double]$Part) {
    $sorted = $Values | Sort-Object
    $sorted[[Math]::Min($sorted.Count - 1, [int]($sorted.Count * $Part))]
}
$data = Join-Path ([IO.Path]::GetTempPath()) ("designer-soak-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force $data | Out-Null
$before = $env:DESIGNER_DATA_DIR
$app = $null
$problems = @()
try {
    $env:DESIGNER_DATA_DIR = $data
    $app = Start-Process $Exe -PassThru -RedirectStandardError (Join-Path $data 'log.txt') -ArgumentList '--page 0 --screen design --size 1440x900'
    $null = $app.Handle
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (($window = [Soak]::Find($app.Id)) -eq [IntPtr]::Zero -and $clock.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 100 }
    if ($window -eq [IntPtr]::Zero) { throw 'The window did not open' }
    Start-Sleep 3
    $soak = New-Object Soak($app, $window, $Seed)
    $soak.Run($Minutes * 60)
    $app.Refresh()
    if ($soak.Hung) { $problems += 'the window stopped answering' }
    if ($app.HasExited) { $problems += 'it ended by itself with {0:X8}' -f $app.ExitCode }
    elseif ($Picture) { Start-Sleep 1; $soak.Save([IO.Path]::GetFullPath($Picture)) }
    # The first sixth is left out: histories and caches are filling up.
    $samples = @($soak.Samples | Select-Object -Skip ([int]($soak.Samples.Count / 6)))
    $part = [Math]::Max(1, [int]($samples.Count / 4))
    $first = @($samples | Select-Object -First $part); $last = @($samples | Select-Object -Last $part)
    $change = 1..3 | ForEach-Object { $n = $_; (Get-Rank ($last | ForEach-Object { $_[$n] }) 0.5) - (Get-Rank ($first | ForEach-Object { $_[$n] }) 0.5) }
    '{0} actions in {1} cycles' -f $soak.Actions, $soak.Cycles
    'Memory {0:N0} MB at the end, {1:+0;-0;0} MB; handles {2:+0;-0;0}; graphic objects {3:+0;-0;0}' -f $last[-1][1], $change[0], $change[1], $change[2]
    'Answers in ms: median {0:N1}, p99 {1:N1}, worst {2:N1}' -f (Get-Rank $soak.Answers 0.5), (Get-Rank $soak.Answers 0.99), (Get-Rank $soak.Answers 1)
    if ($change[0] -gt $Growth) { $problems += 'memory keeps growing' }
    if ($change[1] -gt 50 -or $change[2] -gt 50) { $problems += 'handles keep growing' }
}
finally {
    $env:DESIGNER_DATA_DIR = $before
    if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force -Confirm:$false; $app.WaitForExit() }
    $log = @(Get-Content (Join-Path $data 'log.txt') -ErrorAction Ignore | Where-Object { $_ -match 'ERROR|panicked' })
    if ($log) { $problems += "the log has $($log.Count) errors"; $log | Group-Object | Select-Object -First 8 | ForEach-Object { '{0} x {1}' -f $_.Count, $_.Name } }
    Remove-Item -Recurse -Force $data -ErrorAction Ignore
}
if ($problems) { "FAIL: $($problems -join '; ')"; exit 1 }
'ok'
