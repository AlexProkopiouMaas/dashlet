param(
    [Parameter(Mandatory=$true)][int]$RootProcessId,
    [Parameter(Mandatory=$true)][string]$OutputDirectory,
    [string]$Label = 'visible',
    [int]$DurationSeconds = 120,
    [int]$IntervalSeconds = 2
)

$ErrorActionPreference = 'Stop'
if ($DurationSeconds -lt 10 -or $IntervalSeconds -lt 1) { throw 'Use at least 10 seconds and a positive interval.' }
[void](Get-Process -Id $RootProcessId)
[void](New-Item -ItemType Directory -Force -Path $OutputDirectory)
if (-not ('DashletMeasurement.Windows' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
namespace DashletMeasurement {
    public static class Windows {
        delegate bool Visitor(IntPtr window, IntPtr data);
        [DllImport("user32.dll")] static extern bool EnumWindows(Visitor visitor, IntPtr data);
        [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Visitor visitor, IntPtr data);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
        [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int size);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
        public static int VisiblePanels(int pid) {
            var panels = new HashSet<IntPtr>();
            Visitor visit = (window, data) => {
                uint owner; GetWindowThreadProcessId(window, out owner);
                if (owner == pid && IsWindowVisible(window)) {
                    var title = new StringBuilder(128); GetWindowText(window, title, 128);
                    if (title.ToString().Equals("dashlet", StringComparison.OrdinalIgnoreCase)) panels.Add(window);
                }
                return true;
            };
            EnumWindows((window, data) => {
                visit(window, data);
                var name = new StringBuilder(128); GetClassName(window, name, 128);
                if (name.ToString() == "Progman" || name.ToString() == "WorkerW") EnumChildWindows(window, visit, data);
                return true;
            }, IntPtr.Zero);
            return panels.Count;
        }
    }
}
'@
}
$rootProcess = Get-Process -Id $RootProcessId
$startedUtc = [DateTime]::UtcNow.ToString('o')
$executableHash = (Get-FileHash -LiteralPath $rootProcess.Path -Algorithm SHA256).Hash
$samples = [Collections.Generic.List[object]]::new()
$previousCpu = @{}
$previousElapsed = 0.0
$clock = [Diagnostics.Stopwatch]::StartNew()
$logicalProcessors = [Environment]::ProcessorCount
$csvPath = Join-Path $OutputDirectory "$Label.csv"
$nextProgressAt = 60

while ($clock.Elapsed.TotalSeconds -le $DurationSeconds) {
    # Restrict discovery to Dashlet and WebView2; do not record command lines.
    $tree = @(Get-CimInstance Win32_Process -Filter "Name='dashlet.exe' OR Name='msedgewebview2.exe'")
    $ids = [Collections.Generic.HashSet[int]]::new()
    [void]$ids.Add($RootProcessId)
    do {
        $added = $false
        foreach ($process in $tree) {
            if ($ids.Contains([int]$process.ParentProcessId) -and $ids.Add([int]$process.ProcessId)) { $added = $true }
        }
    } while ($added)
    if (-not (Get-Process -Id $RootProcessId -ErrorAction SilentlyContinue)) { throw 'Dashlet exited during measurement.' }

    $cpuDelta = 0.0; $working = 0L; $private = 0L; $handles = 0; $count = 0
    $currentCpu = @{}
    foreach ($processId in $ids) {
        $process = Get-Process -Id $processId -ErrorAction SilentlyContinue
        if (-not $process) { continue }
        $key = '{0}:{1}' -f $processId,$process.StartTime.Ticks
        $currentCpu[$key] = $process.TotalProcessorTime.TotalSeconds
        if ($previousCpu.ContainsKey($key)) { $cpuDelta += [Math]::Max(0.0,$currentCpu[$key]-$previousCpu[$key]) }
        $working += $process.WorkingSet64
        $private += $process.PrivateMemorySize64
        $handles += $process.HandleCount
        $count++
    }
    $elapsed = $clock.Elapsed.TotalSeconds
    $cpuPercent = if ($previousElapsed -gt 0) { 100*$cpuDelta/($elapsed-$previousElapsed)/$logicalProcessors } else { 0 }
    $sample = [pscustomobject]@{
        ElapsedSeconds = [Math]::Round($elapsed,3)
        CpuPercent = [Math]::Round($cpuPercent,4)
        WorkingSetMiB = [Math]::Round($working/1MB,2)
        PrivateMiB = [Math]::Round($private/1MB,2)
        Processes = $count
        Handles = $handles
        VisiblePanels = [DashletMeasurement.Windows]::VisiblePanels($RootProcessId)
    }
    # Keep partial data if a terminal/server is interrupted during an extended run.
    $sample | Export-Csv -LiteralPath $csvPath -NoTypeInformation -Encoding UTF8 -Append:($samples.Count -gt 0)
    $samples.Add($sample)
    if ($elapsed -ge $nextProgressAt) {
        '{0}: {1:n0}s, CPU {2:n3}%, private {3:n2} MiB, handles {4}, visible panels {5}' -f $Label,$elapsed,$sample.CpuPercent,$sample.PrivateMiB,$sample.Handles,$sample.VisiblePanels
        $nextProgressAt += 60
    }
    $previousCpu = $currentCpu
    $previousElapsed = $elapsed
    Start-Sleep -Seconds $IntervalSeconds
}

$steady = @($samples | Where-Object { $_.ElapsedSeconds -ge [Math]::Min(30,$DurationSeconds/4) })
$first = @($steady | Select-Object -First 5)
$last = @($steady | Select-Object -Last 5)
$summary = [pscustomobject]@{
    Label = $Label
    StartedUtc = $startedUtc
    ExecutableSha256 = $executableHash
    DurationSeconds = [Math]::Round($clock.Elapsed.TotalSeconds,1)
    LogicalProcessors = $logicalProcessors
    Samples = $samples.Count
    AverageCpuPercent = [Math]::Round(($steady | Measure-Object CpuPercent -Average).Average,4)
    PeakCpuPercent = ($steady | Measure-Object CpuPercent -Maximum).Maximum
    AverageWorkingSetMiB = [Math]::Round(($steady | Measure-Object WorkingSetMiB -Average).Average,2)
    PeakWorkingSetMiB = ($steady | Measure-Object WorkingSetMiB -Maximum).Maximum
    PrivateMiBChange = [Math]::Round((($last | Measure-Object PrivateMiB -Average).Average-($first | Measure-Object PrivateMiB -Average).Average),2)
    HandlesChange = [Math]::Round((($last | Measure-Object Handles -Average).Average-($first | Measure-Object Handles -Average).Average),1)
    VisibleSamples = @($samples | Where-Object VisiblePanels -gt 0).Count
    HiddenSamples = @($samples | Where-Object VisiblePanels -eq 0).Count
    SteadyVisibleSamples = @($steady | Where-Object VisiblePanels -gt 0).Count
    SteadyHiddenSamples = @($steady | Where-Object VisiblePanels -eq 0).Count
    MaximumVisiblePanels = ($samples | Measure-Object VisiblePanels -Maximum).Maximum
}
$summary | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $OutputDirectory "$Label-summary.json") -Encoding UTF8
$summary | ConvertTo-Json
