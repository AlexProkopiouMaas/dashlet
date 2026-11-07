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
$samples = [Collections.Generic.List[object]]::new()
$previousCpu = @{}
$previousElapsed = 0.0
$clock = [Diagnostics.Stopwatch]::StartNew()
$logicalProcessors = [Environment]::ProcessorCount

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
    $samples.Add([pscustomobject]@{
        ElapsedSeconds = [Math]::Round($elapsed,3)
        CpuPercent = [Math]::Round($cpuPercent,4)
        WorkingSetMiB = [Math]::Round($working/1MB,2)
        PrivateMiB = [Math]::Round($private/1MB,2)
        Processes = $count
        Handles = $handles
    })
    $previousCpu = $currentCpu
    $previousElapsed = $elapsed
    Start-Sleep -Seconds $IntervalSeconds
}

$samples | Export-Csv -LiteralPath (Join-Path $OutputDirectory "$Label.csv") -NoTypeInformation -Encoding UTF8
$steady = @($samples | Where-Object { $_.ElapsedSeconds -ge [Math]::Min(30,$DurationSeconds/4) })
$first = @($steady | Select-Object -First 5)
$last = @($steady | Select-Object -Last 5)
$summary = [pscustomobject]@{
    Label = $Label
    DurationSeconds = [Math]::Round($clock.Elapsed.TotalSeconds,1)
    LogicalProcessors = $logicalProcessors
    Samples = $samples.Count
    AverageCpuPercent = [Math]::Round(($steady | Measure-Object CpuPercent -Average).Average,4)
    PeakCpuPercent = ($steady | Measure-Object CpuPercent -Maximum).Maximum
    AverageWorkingSetMiB = [Math]::Round(($steady | Measure-Object WorkingSetMiB -Average).Average,2)
    PeakWorkingSetMiB = ($steady | Measure-Object WorkingSetMiB -Maximum).Maximum
    PrivateMiBChange = [Math]::Round((($last | Measure-Object PrivateMiB -Average).Average-($first | Measure-Object PrivateMiB -Average).Average),2)
    HandlesChange = [Math]::Round((($last | Measure-Object Handles -Average).Average-($first | Measure-Object Handles -Average).Average),1)
}
$summary | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $OutputDirectory "$Label-summary.json") -Encoding UTF8
$summary | ConvertTo-Json
