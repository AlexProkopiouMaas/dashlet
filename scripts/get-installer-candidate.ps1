param(
    [Parameter(Mandatory=$true)][string]$SourceRunId,
    [Parameter(Mandatory=$true)][string]$DestinationDirectory,
    [Parameter(Mandatory=$true)][string]$ReportDirectory
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:DASHLET_ISOLATED_INSTALLER_TEST -ne '1') {
    throw 'Only run on a disposable GitHub-hosted Windows runner'
}
if ($SourceRunId -notmatch '^\d+$') { throw 'Source run ID must be numeric' }
$temporaryRoot = [IO.Path]::GetFullPath($env:RUNNER_TEMP).TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
foreach ($targetDirectory in @($DestinationDirectory, $ReportDirectory)) {
    if (-not [IO.Path]::GetFullPath($targetDirectory).StartsWith($temporaryRoot, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Candidate and report directories must be inside RUNNER_TEMP'
    }
}
function Read-GitHub([string]$Endpoint) {
    $response = gh api $Endpoint
    if ($LASTEXITCODE) { throw "GitHub read failed: $Endpoint" }
    $response | ConvertFrom-Json
}
$repository = $env:GITHUB_REPOSITORY
$sourceRun = Read-GitHub "repos/$repository/actions/runs/$SourceRunId"
if ($sourceRun.status -ne 'completed' -or $sourceRun.repository.full_name -ne $repository -or
    $sourceRun.head_repository.full_name -ne $repository -or $sourceRun.path -ne '.github/workflows/windows-installer.yml') {
    throw 'Only a completed same-repository installer workflow run may supply a candidate'
}
$sourceJobs = Read-GitHub "repos/$repository/actions/runs/$SourceRunId/attempts/$($sourceRun.run_attempt)/jobs"
$buildJobs = @($sourceJobs.jobs | Where-Object name -eq 'installer')
if ($buildJobs.Count -ne 1) { throw 'Expected one source installer job' }
foreach ($requiredStep in @('Check frontend and Rust', 'Build release installer')) {
    $step = @($buildJobs[0].steps | Where-Object name -eq $requiredStep)
    if ($step.Count -ne 1 -or $step[0].conclusion -ne 'success') { throw "Source did not pass $requiredStep" }
}
$sourceEvidence = Join-Path $ReportDirectory "source-run-$SourceRunId"
if (Test-Path -LiteralPath $sourceEvidence) { throw 'Source evidence directory already exists' }
gh run download $SourceRunId --repo $repository --name "windows-installer-$SourceRunId-$($sourceRun.run_attempt)" --dir $sourceEvidence
if ($LASTEXITCODE) { throw 'Source evidence download failed' }
$manifest = Get-Content -LiteralPath (Join-Path $sourceEvidence 'installer.json') -Raw | ConvertFrom-Json
if ($manifest.commit -notmatch '^[a-f0-9]{40}$' -or $manifest.installerSha256 -notmatch '^[A-Fa-f0-9]{64}$') {
    throw 'Source evidence is missing a build commit or installer hash'
}
$buildCommit = Read-GitHub "repos/$repository/commits/$($manifest.commit)"
if ($manifest.commit -ne $sourceRun.head_sha -and -not ($buildCommit.parents.sha -contains $sourceRun.head_sha)) {
    throw 'Recorded build commit is not the source head or its PR merge commit'
}
# Compare the complete application tree of the ACTUAL build (including a PR's
# merge result), not just its branch head. Root docs/harness changes may differ.
$sourceRoot = Read-GitHub "repos/$repository/git/trees/$($manifest.commit)"
$sourceApp = @($sourceRoot.tree | Where-Object { $_.path -eq 'dashlet' -and $_.type -eq 'tree' })
$currentApp = git rev-parse HEAD:dashlet
if ($LASTEXITCODE -or $sourceApp.Count -ne 1 -or $sourceApp[0].sha -ne $currentApp.Trim()) {
    throw 'Application sources differ from the built candidate; run a fresh build'
}
$config = Get-Content -LiteralPath (Join-Path $PSScriptRoot '../dashlet/src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json
if ($manifest.version -ne $config.version) { throw 'Candidate version differs from current configuration' }
if ((Test-Path -LiteralPath $DestinationDirectory) -and @(Get-ChildItem -LiteralPath $DestinationDirectory).Count) {
    throw 'Candidate destination must be empty'
}
gh run download $SourceRunId --repo $repository --name "installer-candidate-$SourceRunId-$($sourceRun.run_attempt)" --dir $DestinationDirectory
if ($LASTEXITCODE) { throw 'Candidate download failed' }
$candidates = @(Get-ChildItem -LiteralPath $DestinationDirectory -File)
if ($candidates.Count -ne 1 -or $candidates[0].Name -ne "Dashlet_$($config.version)_x64-setup.exe" -or
    (Get-FileHash -LiteralPath $candidates[0].FullName).Hash -ne $manifest.installerSha256) {
    throw 'Candidate filename or SHA-256 does not match its recorded build'
}
[ordered]@{
    sourceRunUrl = $sourceRun.html_url; sourceAttempt = $sourceRun.run_attempt
    buildCommit = $manifest.commit; applicationTree = $currentApp.Trim()
    currentCommit = $env:GITHUB_SHA; installerSha256 = $manifest.installerSha256
    sourceChecks = 'Frontend/Rust checks and release build passed on source run'
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $ReportDirectory 'candidate-provenance.json') -Encoding utf8
"DASHLET_INSTALLER_SOURCE_RUN=$SourceRunId" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
'Restored hash-verified candidate with identical application sources; current runner still performs fresh install/UI/startup/uninstall checks.'
