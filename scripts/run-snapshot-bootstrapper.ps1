# User-launched entry point for a snapshot-protected existing VirtualBox guest.
# Staged beside test-config.json, rollback.json, validation.tar and the candidate.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$expectedDisposableVmUuid = '5b0bdee1-258d-49ea-bf7f-0daf00b9b3c3'
$config = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'test-config.json') -Raw | ConvertFrom-Json
$hardware = Get-CimInstance Win32_ComputerSystem
$product = Get-CimInstance Win32_ComputerSystemProduct
if ($config.vmUuid -ne $expectedDisposableVmUuid -or $hardware.Model -ne 'VirtualBox' -or
    $product.UUID -ne $expectedDisposableVmUuid -or
    $env:COMPUTERNAME -ne $config.computerName) {
    throw 'This test is restricted to the documented Dashlet-M5-Windows10 disposable clone'
}
$rollback = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'rollback.json') -Raw | ConvertFrom-Json
if ($rollback.vmUuid -ne $expectedDisposableVmUuid -or $rollback.snapshotUuid -notmatch '^[a-f0-9-]{36}$') {
    throw 'A matching rollback snapshot is required before runtime removal'
}
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    # The user starts this file and handles Windows' elevation prompt manually.
    $arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $PSCommandPath + '"'
    $elevated = Start-Process powershell.exe -Verb RunAs -ArgumentList $arguments -Wait -PassThru
    exit $elevated.ExitCode
}
$resultRoot = '\\VBOXSVR\DashletM5Results\bootstrapper'
if (-not (Test-Path -LiteralPath $resultRoot -PathType Container)) {
    throw 'The isolated results share is unavailable; refusing to start the test'
}
$report = [ordered]@{
    status='running'; startedUtc=[DateTime]::UtcNow.ToString('o')
    vmUuid=$product.UUID; snapshotUuid=$rollback.snapshotUuid
    sourceCommit=$config.sourceCommit
    scope='Snapshot-protected Dashlet-M5-Windows10 disposable clone; bootstrapper test only, not Windows 10 support certification'
    runtimeRemovalAttempted=$false; installerHarnessStarted=$false; appInstallerAttempted=$false; appInstallerExitCode=$null
}
$reportPath = Join-Path $resultRoot 'bootstrapper.json'
function Save-Report { $report | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $reportPath -Encoding UTF8 }
Save-Report
$localRoot = Join-Path $env:TEMP ('Dashlet-M5-Bootstrapper-' + [Guid]::NewGuid().ToString('N'))
try {
    foreach ($path in @((Join-Path $env:LOCALAPPDATA 'Dashlet'), (Join-Path $env:APPDATA 'com.dashlet.app'),
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Dashlet')) {
        if (Test-Path -LiteralPath $path) { throw 'Pre-existing Dashlet data found; refusing to modify it' }
    }
    if (Get-Process dashlet -ErrorAction SilentlyContinue) { throw 'Dashlet is already running' }
    if ([Microsoft.Win32.Registry]::GetValue('HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run','Dashlet',$null)) {
        throw 'Pre-existing Dashlet startup entry found'
    }
    [void](New-Item -ItemType Directory -Path $localRoot)
    foreach ($name in @('node.exe','validation.tar','WebView2Loader.dll','Dashlet_0.1.0_x64-setup.exe')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination (Join-Path $localRoot $name)
    }
    foreach ($check in @(
        @{name='node.exe'; hash=$config.nodeSha256},
        @{name='validation.tar'; hash=$config.validationTarSha256},
        @{name='WebView2Loader.dll'; hash=$config.webView2LoaderSha256}
    )) {
        if ([string]::IsNullOrWhiteSpace($check.hash) -or
            (Get-FileHash -LiteralPath (Join-Path $localRoot $check.name) -Algorithm SHA256).Hash -ne $check.hash) {
            throw ($check.name + ' does not match the staged test manifest')
        }
    }
    & tar.exe -xf (Join-Path $localRoot 'validation.tar') -C $localRoot
    if ($LASTEXITCODE) { throw 'Test payload extraction failed' }
    $candidate = Join-Path $localRoot 'Dashlet_0.1.0_x64-setup.exe'
    if ((Get-FileHash -LiteralPath $candidate -Algorithm SHA256).Hash -ne $config.installerSha256) {
        throw 'Installer does not match the verified candidate'
    }
    $probe = Join-Path $localRoot 'scripts/probe-webview2.ps1'
    $loader = Join-Path $localRoot 'WebView2Loader.dll'
    $report.runtimeBefore = & $probe -Loader $loader | ConvertFrom-Json
    Save-Report
    if ($report.runtimeBefore.available) {
        $key = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Microsoft EdgeWebView'
        $entry = Get-ItemProperty -LiteralPath $key
        $match = [regex]::Match($entry.UninstallString, '^"(?<exe>.+\\Microsoft\\EdgeWebView\\Application\\(?<version>\d+\.\d+\.\d+\.\d+)\\Installer\\setup\.exe)" --uninstall --msedgewebview --system-level --verbose-logging$')
        if (-not $match.Success) { throw 'Registered Microsoft uninstall command is not the expected form' }
        $expected = Join-Path ${env:ProgramFiles(x86)} ('Microsoft/EdgeWebView/Application/' + $match.Groups['version'].Value + '/Installer/setup.exe')
        $uninstaller = [IO.Path]::GetFullPath($match.Groups['exe'].Value)
        if ($uninstaller -ne [IO.Path]::GetFullPath($expected)) { throw 'Unexpected runtime uninstall path' }
        $signature = Get-AuthenticodeSignature -LiteralPath $uninstaller
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'CN=Microsoft Corporation(?:,|$)') {
            throw 'Runtime uninstaller is not validly Microsoft-signed'
        }
        $report.runtimeRemovalAttempted = $true
        $report.removalMethod = 'Registered Microsoft uninstall command; no force flags, registry deletion or file removal'
        $report.noRemoveBefore = $entry.NoRemove
        Save-Report
        $removal = Start-Process -FilePath $uninstaller -ArgumentList @('--uninstall','--msedgewebview','--system-level','--verbose-logging') -PassThru
        if (-not $removal.WaitForExit(180000)) { throw 'Microsoft uninstaller is still waiting; do not force removal' }
        $report.removalExitCode = $removal.ExitCode
    }
    $report.runtimeAfterRemoval = & $probe -Loader $loader | ConvertFrom-Json
    Save-Report
    if ($report.runtimeAfterRemoval.available -or $report.runtimeAfterRemoval.hresult -ne -2147024894) {
        throw 'Runtime remains available; refusing to simulate absence or claim bootstrapper coverage'
    }
    $report.status = 'runtime-absent-awaiting-network'
    Save-Report
    Write-Host 'Microsoft’s loader API has confirmed that WebView2 is genuinely absent.'
    Write-Host 'Keep this script open. Connect the disposable VM’s NAT adapter, then continue here.'
    $networkConfirmation = Read-Host 'Type CONNECTED after connecting the VM NAT adapter'
    if ($networkConfirmation -cne 'CONNECTED') { throw 'Network was not explicitly enabled; stopping before installer setup' }
    $endpoint = Invoke-WebRequest -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -Method Head -UseBasicParsing -MaximumRedirection 5 -TimeoutSec 30
    if ([int]$endpoint.StatusCode -ne 200) { throw 'Microsoft WebView2 bootstrapper URL is not reachable; stopping before installer setup' }
    $report.bootstrapperEndpointStatus = [int]$endpoint.StatusCode
    $report.bootstrapperEndpointUri = $endpoint.BaseResponse.ResponseUri.AbsoluteUri
    Save-Report
    $env:PATH = $localRoot + ';' + $env:PATH
    $env:DASHLET_ISOLATED_INSTALLER_TEST = '1'
    $env:DASHLET_TEST_COMMIT = $config.sourceCommit
    $report.installerHarnessStarted = $true
    Save-Report
    & (Join-Path $localRoot 'scripts/check-installer.ps1') -VirtualBoxUuid $config.vmUuid -VirtualBoxComputerName $config.computerName -ExpectMissingRuntime -WebView2Loader $loader -Installer $candidate -ReportDirectory (Join-Path $localRoot 'report')
    $report.status = 'passed'
    Write-Host 'Bootstrapper and installed-app checks passed. The host will restore the VM snapshot.'
} catch {
    $report.status = 'failed'
    $report.error = $_.Exception.Message
    Write-Host ('Test stopped: ' + $_.Exception.Message)
    Write-Host 'Do not force removal. The host can restore the rollback snapshot.'
} finally {
    $localReport = Join-Path $localRoot 'report'
    if (Test-Path -LiteralPath $localReport) {
        $installerReportPath = Join-Path $localReport 'installer.json'
        if (Test-Path -LiteralPath $installerReportPath) {
            $installerReport = Get-Content -LiteralPath $installerReportPath -Raw | ConvertFrom-Json
            $report.appInstallerAttempted = [bool]$installerReport.installerAttempted
            $report.appInstallerExitCode = $installerReport.setupExitCode
        }
        foreach ($file in Get-ChildItem -LiteralPath $localReport -File) {
            Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $resultRoot $file.Name)
        }
    }
    $report.finishedUtc = [DateTime]::UtcNow.ToString('o')
    Save-Report
}
