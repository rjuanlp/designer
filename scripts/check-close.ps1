# Closes the application with unsaved changes several times and checks that it
# ends without an error.
#
# This is not a unit test because the failure it guards against, a graphics
# library unloaded too early, needs the real executable: test programs keep
# that library loaded.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-close.ps1
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\designer.exe'),
    [int]$Times = 6
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Win {
    delegate bool Visit(IntPtr window, IntPtr data);
    [DllImport("user32")] static extern bool EnumWindows(Visit visit, IntPtr data);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int size);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32")] static extern int GetWindowTextLength(IntPtr window);
    /// The window with a title: .NET may take for the main one another that
    /// nobody sees.
    public static IntPtr Titled(uint wanted) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, data) => {
            uint process; GetWindowThreadProcessId(window, out process);
            if (process != wanted || !IsWindowVisible(window) || GetWindowTextLength(window) == 0) return true;
            found = window; return false;
        }, IntPtr.Zero);
        return found;
    }
    public static IntPtr Dialog(uint wanted) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, data) => {
            uint process; GetWindowThreadProcessId(window, out process);
            if (process == wanted && IsWindowVisible(window)) {
                var name = new StringBuilder(64); GetClassName(window, name, 64);
                if (name.ToString() == "#32770") found = window;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
# Our own engine asks inside the window: the button that discards the changes.
function Get-DiscardButton([IntPtr]$Window) {
    $automation = [Windows.Automation.AutomationElement]
    foreach ($name in 'Descartar cambios', 'Discard changes') {
        $named = New-Object Windows.Automation.PropertyCondition($automation::NameProperty, $name)
        $found = $automation::FromHandle($Window).FindFirst('Descendants', $named)
        if ($found) { return $found }
    }
}
$root = Join-Path ([IO.Path]::GetTempPath()) ("designer-close-" + [guid]::NewGuid())
$before = $env:DESIGNER_DATA_DIR
$running = @()
$failed = 0
try {
    $running = 1..$Times | ForEach-Object {
        $data = Join-Path $root $_
        New-Item -ItemType Directory -Force $data | Out-Null
        $env:DESIGNER_DATA_DIR = $data
        $started = Start-Process $Exe -PassThru -ArgumentList '--page 0 --screen design --size 1440x900 --select 3'
        $null = $started.Handle
        $started
        Start-Sleep -Milliseconds 700
    }
    Start-Sleep 14
    foreach ($app in $running) {
        $window = [Win]::Titled($app.Id)
        # Delete removes the selected layer, which leaves unsaved changes.
        [void][Win]::PostMessage($window, 0x100, [IntPtr]0x2E, [IntPtr]0x1530001)
        [void][Win]::PostMessage($window, 0x101, [IntPtr]0x2E, [IntPtr]::new(-1051525119))
        Start-Sleep -Milliseconds 500
        [void][Win]::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    }
    foreach ($app in $running) {
        $dialog = [IntPtr]::Zero
        $button = $null
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($dialog -eq 0 -and -not $button -and -not $app.HasExited -and $clock.ElapsedMilliseconds -lt 8000) {
            Start-Sleep -Milliseconds 100
            $dialog = [Win]::Dialog($app.Id)
            if ($dialog -eq 0) {
                try { $button = Get-DiscardButton ([Win]::Titled($app.Id)) } catch { $button = $null }
            }
        }
        # Without the question, nothing was edited and the run proves nothing.
        if ($dialog -eq 0 -and -not $button) { $failed++; 'FAIL: closed without asking about the changes'; continue }
        Start-Sleep -Milliseconds 300
        # Presses the button that discards the changes.
        if ($button) {
            $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        } else {
            [void][Win]::PostMessage($dialog, 0x466, [IntPtr](-1), [IntPtr]::Zero)
        }
        if (-not $app.WaitForExit(12000)) { $failed++; 'FAIL: still open'; continue }
        if ($app.ExitCode -ne 0) { $failed++; 'FAIL: ended with {0:X8}' -f $app.ExitCode } else { 'ok' }
    }
}
finally {
    $env:DESIGNER_DATA_DIR = $before
    foreach ($app in $running) { if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force -Confirm:$false } }
    Remove-Item -Recurse -Force $root -ErrorAction Ignore
}
if ($failed) { exit 1 }
