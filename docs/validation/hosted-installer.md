# Opt-in hosted installer check

`.github/workflows/windows-installer.yml` builds and exercises the installed release on a disposable GitHub-hosted `windows-2025` runner. It does not run on ordinary pushes or pull-request updates. Its installer scripts refuse local and self-hosted execution, require a fresh Dashlet profile/installation, and never remove WebView2.

## Scope

The runner is **Windows Server 2025**, not a Windows 11 client certification environment. The preflight records the actual OS/image/runtime versions and requires WebView2 to be present. This supplements existing-host checks without altering the user's PC. It does **not** satisfy the missing-runtime bootstrapper, Windows client compatibility, actual sign-in, sleep, shell recovery, or physical display checks.

By default, the job runs the project's frontend/Rust checks and builds the configured NSIS release using locked dependencies. A manual harness-only retry can reuse a verified candidate as described below. It then checks:

- Per-user silent install, version registration, Start Menu shortcut and startup off by default.
- First-run Minimal view, real native defaults, a live CPU reading and installed Settings version.
- The actual startup checkbox enabling and disabling the Run registration via native IPC.
- Saving the position-lock preference, switching to Full, hidden `--autostart` for 15 seconds, and a second launch revealing the same native panel with skip-taskbar styles.
- Preferences surviving restart and silent uninstall; removal of the executable, shortcut and uninstall registration.

Run [42469325392](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42469325392), at application commit `5b16f3f`, passed the frontend checks and all 27 Rust tests and compiled the release executable. Bundling then failed while downloading Tauri's NSIS tool archive with HTTP 504. It produced no installer or installed-runtime evidence. The build step now allows up to three attempts within the same job, retaining its compiled output between attempts; a persistent failure still fails the job.

The UI check uses Playwright attached to the installed WebView2 through a temporary local CDP port. It does not mock IPC. Runtime 150+ ignores environment-variable and HKCU browser-argument overrides for elevated hosts. The harness therefore uses the supported **HKLM per-app policy for `dashlet.exe`**, only after its disposable-runner guard. It refuses to overwrite an existing app policy, removes its entry before ordinary hidden-start tests and in failure cleanup, and never changes production app code or the user's PC. Startup, native window and UI checks still use the unmodified installed executable. Test dependencies live under `.github/installer-check`, separately from the application.

## Starting a run

Check the repository owner's GitHub Actions compute/storage allowances first. This private repository consumes the owner's included allowance, then may incur charges. The job has a 30-minute limit, uses no cache, and retains the small installer candidate and evidence artifacts for one day. Do not enable it merely by pushing a commit.

For a same-repository PR, apply the label **`validate-windows-installer`** after reviewing its code. The `pull_request: labeled` event runs the PR merge ref with read-only repository permissions and no persisted checkout credentials. Fork PRs are excluded. To test a later revision, remove and reapply the label. A merge conflict prevents the pull-request event from running.

Once the workflow exists on the default branch, **Actions → Isolated Windows installer → Run workflow** is also available. A successful run is evidence only for its recorded commit and runner environment; it does not make an incomplete milestone ready to merge.

### Harness-only retries

The PR label **`validate-windows-installer-from-<run-id>`**, or the optional dispatch input `installer_run_id`, restores a candidate from a completed run of this same workflow in this repository. The label works on the unmerged same-repository PR. `scripts/get-installer-candidate.ps1` requires that run's frontend/Rust checks and installer build to have passed, checks that its recorded actual build commit belongs to its head/PR merge, compares the complete `dashlet/` Git tree with the current application tree, and verifies the downloaded setup's version, filename and SHA-256 against the original installation report. Any difference or missing evidence requires a fresh build instead. A previously reused run, whose build steps were skipped, cannot become a new build source.

This mode repeats fresh installation, actual installed-UI/startup, hidden-launch/single-instance and uninstall checks with the corrected harness; it does not recompile unchanged application sources. `candidate-provenance.json` records the original build and current harness commits. The regular PR label still performs a full build. No release is published by either path.

## Evidence

The corrected harness completed successfully in [run 42473428756](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42473428756), using the verified installer from run 42471627626 and unchanged application tree `c1aaa2b203d1476831becd1f3f329b3af34e62ce`. Full fresh-install/UI/startup/hidden-launch/single-instance/preference/uninstall checks passed on Windows Server 2025 with WebView2 156.0.4314.58. The temporary HKLM automation policy was removed before ordinary startup checks. Raw results and source/hash provenance are retained in the milestone evidence directory. This is a passing hosted runtime-present result, separate from clean Windows 11 and missing-runtime coverage.

Download `windows-installer-<run-id>-<attempt>` before it expires. It contains `installer.json`, `ui.json` and app-only screenshots when those stages run. Starting with the harness correction, `installer-candidate-<run-id>-<attempt>` also retains the unsigned setup executable after a successful build, even if a later test fails. Preserve successful results in `docs/validation/milestone-5-evidence` with the run URL and tested SHA, and update `PLAN.md` and the milestone validation report. A configured workflow or a locally parsed script is not a passed installer check. Failed runs retain partial evidence where available; do not silently treat a precondition failure or preflight-only artifact as a completed installation test.

References: [GitHub workflow events](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows), [runner image contents](https://github.com/actions/runner-images/blob/main/images/windows/Windows2025-Readme.md), [Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions), [Playwright WebView2 connection](https://playwright.dev/docs/webview2), [Microsoft's elevated-host explanation and supported policy](https://github.com/MicrosoftEdge/WebView2Feedback/issues/5645#issuecomment-4934355430).
