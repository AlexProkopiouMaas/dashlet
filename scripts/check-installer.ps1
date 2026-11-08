param(
    [switch]$Preflight,
    [string]$Installer,
    [string]$VirtualBoxUuid,
    [string]$VirtualBoxComputerName = 'DASHLET-TEST',
    [switch]$ExpectMissingRuntime,
    [string]$WebView2Loader,
    [Parameter(Mandatory=$true)][string]$ReportDirectory
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
# The test installs/uninstalls Dashlet and changes startup in the test profile.
# Refuse ordinary local/self-hosted machines before creating anything or setup.
# A local VM requires both an explicit UUID and matching guest hardware identity.
$localVm = -not [string]::IsNullOrEmpty($VirtualBoxUuid)
if ($localVm) {
    $hardware = Get-CimInstance Win32_ComputerSystem
    $product = Get-CimInstance Win32_ComputerSystemProduct
    if ($VirtualBoxUuid -notmatch '^[0-9a-fA-F-]{36}$' -or
        $hardware.Model -ne 'VirtualBox' -or $env:COMPUTERNAME -ne $VirtualBoxComputerName -or
        $product.UUID -ne $VirtualBoxUuid -or $env:DASHLET_ISOLATED_INSTALLER_TEST -ne '1') {
        throw 'Disposable VirtualBox guest identity does not match; refusing local installer test'
    }
    $env:DASHLET_DISPOSABLE_VBOX_UUID = $VirtualBoxUuid
    $env:DASHLET_DISPOSABLE_VBOX_COMPUTER = $VirtualBoxComputerName
    $env:RUNNER_TEMP = $env:TEMP
} elseif ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:DASHLET_ISOLATED_INSTALLER_TEST -ne '1') {
    throw 'Only run on a disposable GitHub-hosted Windows runner'
}
if ($ExpectMissingRuntime -and -not $localVm) {
    throw 'Missing-runtime installation requires an identity-verified disposable VM'
}
$reportRoot = [IO.Path]::GetFullPath($ReportDirectory)
$temporaryRoot = [IO.Path]::GetFullPath($env:RUNNER_TEMP).TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
if (-not $reportRoot.StartsWith($temporaryRoot, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Report directory must be inside RUNNER_TEMP'
}
$installDirectory = Join-Path $env:LOCALAPPDATA 'Dashlet'
$settingsDirectory = Join-Path $env:APPDATA 'com.dashlet.app'
$settingsFile = Join-Path $settingsDirectory 'settings.json'
$installedExe = Join-Path $installDirectory 'dashlet.exe'
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Dashlet'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Dashlet.lnk'
. (Join-Path $PSScriptRoot 'installer-registry.ps1')
function Get-StartupValue {
    Get-InstallerRegistryValue 'HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run' 'Dashlet'
}
function Assert-That([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}
# Nothing owned by a pre-existing installation may be replaced or removed.
foreach ($existingPath in @($installDirectory, $settingsDirectory, $uninstallKey, $shortcut)) {
    Assert-That (-not (Test-Path -LiteralPath $existingPath)) "Fresh-profile precondition failed: $existingPath"
}
Assert-That (-not (Get-Process dashlet -ErrorAction SilentlyContinue)) 'Dashlet is already running'
Assert-That ([string]::IsNullOrEmpty((Get-StartupValue))) 'Dashlet startup registration already exists'
$webviewGuid = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$runtimeVersions = @(
    foreach ($baseKey in @('HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node', 'HKEY_LOCAL_MACHINE\SOFTWARE', 'HKEY_CURRENT_USER\SOFTWARE')) {
        $runtimeVersion = Get-InstallerRegistryValue "$baseKey\Microsoft\EdgeUpdate\Clients\$webviewGuid" 'pv'
        if ($runtimeVersion -and $runtimeVersion -ne '0.0.0.0') { $runtimeVersion }
    }
)
$runtimeProbeBefore = $null
if ($ExpectMissingRuntime) {
    Assert-That ($runtimeVersions.Count -eq 0) 'WebView2 registry entries still advertise an installed runtime'
    Assert-That (-not [string]::IsNullOrEmpty($WebView2Loader)) 'The missing-runtime check requires the Microsoft loader API probe'
    $runtimeProbeBefore = & (Join-Path $PSScriptRoot 'probe-webview2.ps1') -Loader $WebView2Loader | ConvertFrom-Json
    Assert-That (-not $runtimeProbeBefore.available -and $runtimeProbeBefore.hresult -eq -2147024894) 'Microsoft loader API did not confirm ERROR_FILE_NOT_FOUND for WebView2'
} else {
    Assert-That ($runtimeVersions.Count -gt 0) 'This check requires WebView2 present; it does not simulate a missing runtime'
}
[void](New-Item -ItemType Directory -Force -Path $reportRoot)
$report = [ordered]@{
    status = 'preflight-passed'; startedUtc = [DateTime]::UtcNow.ToString('o')
    os = (Get-CimInstance Win32_OperatingSystem).Caption
    osVersion = [Environment]::OSVersion.Version.ToString()
    image = $(if ($localVm) { 'Local VirtualBox Windows client' } else { $env:ImageVersion }); runtimeVersions = $runtimeVersions
    elevated = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    commit = $(if ($localVm) { $env:DASHLET_TEST_COMMIT } else { $env:GITHUB_SHA })
    installerSourceRun = $env:DASHLET_INSTALLER_SOURCE_RUN
    runUrl = $(if ($localVm) { $null } else { "https://github.com/$env:GITHUB_REPOSITORY/actions/runs/$env:GITHUB_RUN_ID" })
    scope = $(if ($ExpectMissingRuntime) { 'Disposable Windows client VM, Microsoft loader confirms missing WebView2 before setup; bootstrapper test pending' } elseif ($localVm) { 'Disposable local Windows client VirtualBox guest, fresh Dashlet profile, WebView2 present; not a missing-runtime or real sign-in test' } else { 'Disposable hosted Windows Server, fresh Dashlet profile, WebView2 already present; not Windows client certification or a real sign-in test' })
    virtualBoxUuid = $(if ($localVm) { $VirtualBoxUuid } else { $null })
    expectedRuntimeState = $(if ($ExpectMissingRuntime) { 'absent' } else { 'present' })
    runtimeProbeBefore = $runtimeProbeBefore
    setupDescendants = @()
    setupStartedUtc = $null
    setupExitCode = $null
    installerAttempted = $false
    checks = [Collections.Generic.List[string]]::new()
}
$reportFile = Join-Path $reportRoot 'installer.json'
$report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $reportFile -Encoding utf8
if ($Preflight) { return }

function Invoke-Installer([string]$Executable, [string[]]$Arguments, [switch]$ObserveBootstrapper) {
    if ($ObserveBootstrapper) {
        $report.installerAttempted = $true
        $report.setupStartedUtc = [DateTime]::UtcNow.ToString('o')
    }
    $setup = Start-Process -FilePath $Executable -ArgumentList $Arguments -WindowStyle Hidden -PassThru
    if ($ObserveBootstrapper) {
        $deadline = [DateTime]::UtcNow.AddMinutes(5)
        $descendants = [Collections.Generic.HashSet[uint32]]::new()
        [void]$descendants.Add([uint32]$setup.Id)
        $observed = @{}
        while (-not $setup.WaitForExit(500)) {
            if ([DateTime]::UtcNow -gt $deadline) { throw 'Runtime bootstrapper setup exceeded five minutes' }
            $processes = @(Get-CimInstance Win32_Process)
            do {
                $count = $descendants.Count
                foreach ($process in $processes) {
                    if ($descendants.Contains([uint32]$process.ParentProcessId)) { [void]$descendants.Add([uint32]$process.ProcessId) }
                }
            } while ($descendants.Count -gt $count)
            foreach ($process in $processes) {
                if ($descendants.Contains([uint32]$process.ProcessId) -and -not $observed.ContainsKey($process.ProcessId)) {
                    $observed[$process.ProcessId] = $process | Select-Object ProcessId,ParentProcessId,Name,CommandLine
                }
            }
        }
        $report.setupDescendants = @($observed.Values)
    } elseif (-not $setup.WaitForExit(120000)) { throw 'Setup did not finish within two minutes' }
    if ($ObserveBootstrapper) { $report.setupExitCode = $setup.ExitCode }
    Assert-That ($setup.ExitCode -eq 0) "Setup returned $($setup.ExitCode)"
}
function Wait-For([scriptblock]$Condition, [string]$Message) {
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    do {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 250
    } while ([DateTime]::UtcNow -lt $deadline)
    throw $Message
}
function Stop-OwnedApp {
    foreach ($running in @(Get-Process dashlet -ErrorAction SilentlyContinue)) {
        Assert-That ($running.Path -eq $installedExe) 'Refusing to stop an unrelated Dashlet executable'
        Stop-Process -Id $running.Id -Force
        [void]$running.WaitForExit(10000)
    }
}
function Get-UserPreferences {
    $settings = Get-Content -LiteralPath $settingsFile -Raw | ConvertFrom-Json
    $preferences = [ordered]@{}
    foreach ($property in $settings.PSObject.Properties) {
        # Popup positioning is recalculated for the current content/work area.
        # Preserve every user choice, while allowing that generated coordinate.
        if ($property.Name -ne 'position') { $preferences[$property.Name] = $property.Value }
    }
    $preferences | ConvertTo-Json -Depth 8 -Compress
}
$browserPolicy = $null
$browserPolicyConfigured = $false
$browserEnvironmentConfigured = $false
$launchedProcess = $null
try {
    Assert-That (-not [string]::IsNullOrEmpty($Installer)) 'Installer path is required'
    $candidate = Get-Item -LiteralPath $Installer
    $config = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../dashlet/src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json
    $report.version = $config.version
    $report.installerSha256 = (Get-FileHash -LiteralPath $candidate.FullName -Algorithm SHA256).Hash
    Add-Type -Path (Join-Path $PSScriptRoot 'installer-windows.cs')
    Invoke-Installer $candidate.FullName @('/S') -ObserveBootstrapper:$ExpectMissingRuntime
    if ($ExpectMissingRuntime) {
        # A successful setup exit alone is insufficient: discover the runtime
        # through Microsoft's loader, then exercise the real installed UI below.
        $report.runtimeProbeAfter = & (Join-Path $PSScriptRoot 'probe-webview2.ps1') -Loader $WebView2Loader | ConvertFrom-Json
        Assert-That ($report.runtimeProbeAfter.available -and $report.runtimeProbeAfter.hresult -eq 0) 'Installer did not make a WebView2 runtime available'
        Assert-That (@($report.setupDescendants | Where-Object Name -ieq 'MicrosoftEdgeWebview2Setup.exe').Count -gt 0) 'Microsoft bootstrapper process was not observed under setup; inspect evidence before claiming bootstrapper coverage'
        $report.scope = 'Disposable Windows client VM, genuine runtime absent before setup; bootstrapper and installed app lifecycle checked; not Windows 10 support certification'
        $report.checks.Add('Microsoft loader confirmed runtime absent before setup and available afterward')
    }
    Assert-That (Test-Path -LiteralPath $installedExe) 'Installed executable missing'
    $report.executableSha256 = (Get-FileHash -LiteralPath $installedExe -Algorithm SHA256).Hash
    Assert-That ((Get-ItemProperty -LiteralPath $uninstallKey).DisplayVersion -eq $config.version) 'Installed version differs'
    Assert-That (Test-Path -LiteralPath $shortcut) 'Start Menu shortcut missing'
    Assert-That ([string]::IsNullOrEmpty((Get-StartupValue))) 'Install enabled startup by default'
    Assert-That (-not (Test-Path -LiteralPath $settingsFile)) 'Installer unexpectedly wrote preferences'
    $report.checks.Add('Fresh install, version, shortcut, startup off, no seeded preferences')

    # Runtime 150+ intentionally ignores env/HKCU overrides for elevated hosts.
    # Use Microsoft's supported HKLM policy, scoped to dashlet.exe, only in this
    # disposable runner. Never change app code or downgrade the runtime for tests.
    Assert-That (-not (Get-NetTCPConnection -LocalPort 9222 -State Listen -ErrorAction SilentlyContinue)) 'CDP port is already in use'
    Assert-That ($report.elevated -or $localVm) 'The hosted automation policy requires the elevated disposable runner'
    if ($report.elevated) {
        $browserPolicy = [Microsoft.Win32.Registry]::LocalMachine.CreateSubKey('SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments')
        Assert-That (-not ($browserPolicy.GetValueNames() -contains 'dashlet.exe')) 'Refusing to overwrite a pre-existing Dashlet browser policy'
        $browserPolicy.SetValue('dashlet.exe', '--remote-debugging-port=9222', [Microsoft.Win32.RegistryValueKind]::String)
        $browserPolicyConfigured = $true
        $report.automationPolicy = 'Temporary HKLM AdditionalBrowserArguments for dashlet.exe'
    } else {
        Assert-That ([string]::IsNullOrEmpty($env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS)) 'Refusing to replace existing WebView2 browser arguments'
        $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9222'
        $browserEnvironmentConfigured = $true
        $report.automationPolicy = 'Process-only WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS for non-elevated guest'
    }
    $env:DASHLET_REPORT_DIRECTORY = $reportRoot
    $env:DASHLET_INSTALLED_EXE = $installedExe
    $env:DASHLET_EXPECTED_VERSION = $config.version
    $launchedProcess = Start-Process -FilePath $installedExe -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $reportRoot 'app-stdout.log') -RedirectStandardError (Join-Path $reportRoot 'app-stderr.log')
    Wait-For {
        if ($launchedProcess.HasExited) { throw "Installed app exited before automation attached: $($launchedProcess.ExitCode)" }
        @(Get-NetTCPConnection -LocalPort 9222 -State Listen -ErrorAction SilentlyContinue).Count -gt 0
    } 'WebView2 CDP endpoint did not start'
    node (Join-Path $PSScriptRoot '../.github/installer-check/check-ui.mjs')
    Assert-That ($LASTEXITCODE -eq 0) 'Installed UI check failed; see ui.json'
    $report.checks.Add('First-run minimal/default settings, live reading, version, startup enable/disable via actual UI, saved lock preference, Full view')
    $settingsHash = (Get-FileHash -LiteralPath $settingsFile).Hash
    $preferencesBeforeRestart = Get-UserPreferences
    $report.settingsBeforeRestart = Get-Content -LiteralPath $settingsFile -Raw | ConvertFrom-Json
    Stop-OwnedApp
    if ($browserPolicy) {
        $browserPolicy.DeleteValue('dashlet.exe', $false)
        $browserPolicyConfigured = $false
        $browserPolicy.Dispose()
        $browserPolicy = $null
    }
    if ($browserEnvironmentConfigured) {
        Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
        $browserEnvironmentConfigured = $false
    }
    $report.automationPolicyRemovedBeforeStartupChecks = $true

    $background = Start-Process -FilePath $installedExe -ArgumentList '--autostart' -WindowStyle Hidden -PassThru
    Wait-For { [DashletInstallerWindows]::Panels($background.Id).Length -gt 0 } 'Hidden panel did not initialize'
    $hiddenPanel = [DashletInstallerWindows]::Panels($background.Id)[0]
    $report.hiddenPanel = $hiddenPanel
    # Include frontend initialization and delayed native presentation in observation.
    for ($sample = 0; $sample -lt 30; $sample++) {
        Assert-That (-not $background.HasExited) 'Autostart process exited'
        Assert-That (@([DashletInstallerWindows]::Panels($background.Id) | Where-Object Visible).Count -eq 0) 'Autostart unexpectedly showed a panel'
        Start-Sleep -Milliseconds 500
    }
    $report.checks.Add('Direct --autostart stayed hidden for 15 seconds; actual sign-in not tested')
    $second = Start-Process -FilePath $installedExe -WindowStyle Hidden -PassThru
    Assert-That ($second.WaitForExit(30000)) 'Second launch did not exit'
    Assert-That ($second.ExitCode -eq 0) 'Second launch failed'
    Wait-For { @([DashletInstallerWindows]::Panels($background.Id) | Where-Object Visible).Count -gt 0 } 'Second launch did not reveal original panel'
    Assert-That (@(Get-Process dashlet -ErrorAction SilentlyContinue).Count -eq 1) 'Multiple app instances remain'
    $panel = @([DashletInstallerWindows]::Panels($background.Id) | Where-Object Visible)[0]
    $report.revealedPanel = $panel
    Assert-That ($panel.Handle -eq $hiddenPanel.Handle -and $panel.ToolWindow -and -not $panel.AppWindow) 'Panel identity or skip-taskbar styles incorrect'
    $report.checks.Add('Single instance revealed same HWND with tool-window styles')
    Stop-OwnedApp
    $report.settingsAfterRestart = Get-Content -LiteralPath $settingsFile -Raw | ConvertFrom-Json
    Assert-That ((Get-UserPreferences) -eq $preferencesBeforeRestart) 'User preferences changed across restart'
    $report.checks.Add('All user preferences survived restart; generated popup coordinates may re-anchor')
    $settingsHash = (Get-FileHash -LiteralPath $settingsFile).Hash
    Invoke-Installer (Join-Path $installDirectory 'uninstall.exe') @('/S')
    Wait-For { -not (Test-Path -LiteralPath $installedExe) -and -not (Test-Path -LiteralPath $uninstallKey) -and -not (Test-Path -LiteralPath $shortcut) } 'Uninstall did not finish cleanup'
    Assert-That (-not (Test-Path -LiteralPath $uninstallKey)) 'Uninstall registration remains'
    Assert-That (-not (Test-Path -LiteralPath $shortcut)) 'Start Menu shortcut remains'
    Assert-That ([string]::IsNullOrEmpty((Get-StartupValue))) 'Startup registration remains'
    Assert-That ((Get-FileHash -LiteralPath $settingsFile).Hash -eq $settingsHash) 'Uninstall did not retain preferences'
    $report.checks.Add('Uninstall removed executable, registration and shortcut; retained preferences')
    $report.status = 'passed'
} catch {
    $report.status = 'failed'
    $report.error = $_.Exception.Message
    if ($launchedProcess) {
        try {
            $report.appExited = $launchedProcess.HasExited
            $report.panelsAtFailure = @([DashletInstallerWindows]::Panels($launchedProcess.Id))
            $processes = @(Get-CimInstance Win32_Process)
            $descendantIds = [Collections.Generic.HashSet[uint32]]::new()
            [void]$descendantIds.Add([uint32]$launchedProcess.Id)
            do {
                $previousCount = $descendantIds.Count
                foreach ($process in $processes) {
                    if ($descendantIds.Contains([uint32]$process.ParentProcessId)) { [void]$descendantIds.Add([uint32]$process.ProcessId) }
                }
            } while ($descendantIds.Count -gt $previousCount)
            $report.processesAtFailure = @($processes | Where-Object { $descendantIds.Contains([uint32]$_.ProcessId) } | Select-Object ProcessId,ParentProcessId,Name,CommandLine)
        } catch { $report.diagnosticError = $_.Exception.Message }
    }
    throw
} finally {
    try { Stop-OwnedApp } finally {
        if ($browserPolicy) {
            if ($browserPolicyConfigured) { $browserPolicy.DeleteValue('dashlet.exe', $false) }
            $browserPolicy.Dispose()
        }
        if ($browserEnvironmentConfigured) { Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS }
        $report.finishedUtc = [DateTime]::UtcNow.ToString('o')
        $report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $reportFile -Encoding utf8
    }
}
