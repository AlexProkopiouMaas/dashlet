# Milestone 5 validation

Status: complete; PR #5 merged to `master` and v0.1.0 published. No formatting/reset, shared-runtime removal, display changes or Windows-feature changes were performed.

## Automated checks

From `dashlet/`, `npm test` (1/1), `npm run check` (zero errors/warnings), `npm run build`, and `cargo test --manifest-path src-tauri/Cargo.toml --lib` (27 tests) pass. The x64 per-user NSIS installer builds successfully in the ignored `src-tauri/target-m5` directory.

Original installed 0.1.0 candidate: `Dashlet_0.1.0_x64-setup.exe`, 1,705,186 bytes. SHA-256: `1722897AD82ADDD641608D34F3C88594AA34052FF01BD9BC913FDD7EDD1F5569`. It is unsigned; no in-app updater is configured.

The current-user startup correction at application commit `5b16f3f` built as v0.1.0: 1,702,380 bytes, SHA-256 `939DEEEA1E4C02196A8DDE639D2986FD13C71D872913063BF598782FEE97E840`. This exact candidate passed the clean Windows 11 guest and genuine runtime-absent clone tests, then was published as the v0.1.0 release asset. It did not replace the user's installed app. Hosted run [42469325392](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42469325392) passed source checks (27 Rust tests) and release compilation, then failed to download the NSIS tool archive (HTTP 504); no installer/runtime result is claimed for that run.

## Existing-host runtime checks

Windows 11 Home build 26300 already has WebView2. This is a fresh Dashlet installation on an existing Windows host, not a clean-Windows test.

| Check | Result |
| --- | --- |
| Install | Silent setup exited 0; installed under `%LOCALAPPDATA%\Dashlet`, registered version 0.1.0 and created a Start Menu shortcut. Existing settings hash was unchanged. |
| Startup default | No Dashlet Run entry existed before testing or after the final reinstall. The user later enabled it intentionally for the next sign-in check. |
| Hidden startup | `--autostart` launches remained hidden and responsive in saved popup, top and desktop modes. Fixed the initial implementation that could reveal a pinned panel during frontend bootstrap. |
| Single instance | Second launch exited 0; one process remained, the same HWND became visible, tool-window=true and app-window=false. |
| Upgrade | A **test-only 0.1.1 fixture**, changing version metadata only, installed over 0.1.0 with `/S /UPDATE`. Version registration advanced; settings hash and a seeded startup entry were retained. This fixture is not a published release. |
| Uninstall | Exited 0, removed executable, uninstall registration and Start Menu shortcut. Settings hash remained unchanged. |
| Startup ownership | Final hook retest preserved a seeded entry pointing to another executable and removed an entry pointing to the installed executable. Tauri's built-in cleanup removes the product-name value, so the hook captures/restores foreign registrations around that cleanup. |
| Reinstall | Final candidate 0.1.0 reinstalled and started successfully; settings unchanged and startup off. |
| Installed Settings | User supplied a screenshot showing v0.1.0 and the startup checkbox enabled. A read-only registry check confirms the installed executable with `--autostart` is registered under the current user's Run key. Startup is left enabled at the user's request for tomorrow's check. |
| WebView2 download | The exact bootstrapper URL embedded in the generated NSIS installer returned HTTP 200 and a 1,897,688-byte executable with a valid Microsoft Corporation Authenticode signature. The downloaded file was **not executed**. This proves current download/signature availability only, not installation on a machine missing the runtime. |

Raw results are in [milestone-5-evidence](milestone-5-evidence/). Lifecycle startup entries were deliberately seeded; this does **not** verify the Settings checkbox's enable/disable IPC path.

The manual update instructions use `/UPDATE` to preserve startup registration. Full uninstall retains preferences when the optional application-data removal checkbox is left unchecked. Deleting user preferences was not tested.

## Hosted runner attempt

[Run 42435336326](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42435336326) tested head `671e927` through PR merge commit `7557807ac02fb0937017fb29ec8e6b79d11daa00` on Windows Server 2025 Datacenter image `20261103.298.1`, with WebView2 `156.0.4314.58` already present. Preflight, frontend test, Svelte diagnostics (zero errors/warnings), all 24 Rust tests, production frontend build and NSIS release build passed.

The installed-release step **failed before invoking setup**: PowerShell's registry provider threw for an absent Dashlet value in an existing Run key. This is a harness failure, not evidence of an installer or startup defect. The retained artifact contains preflight evidence only; no hosted installation/UI/uninstallation check passed. Raw [preflight data](milestone-5-evidence/hosted-run-42435336326-preflight.json) and [failure log](milestone-5-evidence/hosted-run-42435336326-failure.log) are retained.

[Issue #6](https://github.com/AlexProkopiouMaas/dashlet/issues/6) tracks the correction in `0ea1374`: registry reads return null for absent keys/values while other failures still surface. Read-only local regression checks cover an existing value, an absent value in an existing key and an absent key. They now run before compilation, and future runs retain the installer candidate for investigation. Hosted verification of the fix remains pending.

Local workflow preparation also passed actionlint 1.7.12, PowerShell parsing, C# compilation, Node syntax, both local-execution refusal guards and dependency lock generation/audit (zero reported vulnerabilities). No installer script was allowed to execute against this PC.

### Second attempt: installation passed, automation attachment failed

[Run 42437945969](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42437945969) tested head `5c0d030` through merge commit `6428dd8ad152bb1551c08d31d7b2777f5c95a72a` on the same image/runtime. The new registry regressions, frontend/Rust checks and release build passed. **Fresh installation succeeded**: executable, version 0.1.0, shortcut, startup off and no seeded preferences were verified. The installer artifact is 1,706,088 bytes, SHA-256 `7630FCD0D6A32DFF5910EFE16A53869B2BAEB4B0C3B4993F9544FCD42F05EBCB`; it is a separately built hosted candidate, not the local candidate above.

The run then timed out waiting for the CDP endpoint. Installed UI, hidden launch, single-instance and uninstall checks did not run. The artifact lacks launch-process diagnostics, so it does not establish whether the app's UI itself failed. Raw [installation evidence](milestone-5-evidence/hosted-run-42437945969-install.json) and [failure log](milestone-5-evidence/hosted-run-42437945969-failure.log) are retained.

[Issue #7](https://github.com/AlexProkopiouMaas/dashlet/issues/7) tracks this. Microsoft's [Runtime 150 elevated-host hardening](https://github.com/MicrosoftEdge/WebView2Feedback/issues/5645#issuecomment-4934355430) explains why the test's environment argument can be ignored on an elevated runner; this fits the symptoms but remains to be verified in Dashlet's run. Correction `0324414` configures the supported per-app HKLM policy only in the guarded disposable runner, cleans it before ordinary startup checks/on failure, and captures launch logs/process state. No production source or shared runtime was changed.

A harness-only retry can reuse this retained candidate after checking the exact application tree and installer hash. The local read-only comparison confirms the original build and current application tree are both `7301e1451ac1f259895c99e4c7741ed7bfcd1642`; its recorded frontend/Rust and installer-build steps passed. Workflow lint, PowerShell parsing and refusal guards pass after these corrections. Policy behavior and the remaining installed-runtime checks still require the retry's results.

### Third attempt and current correction

[Run 42439746264](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42439746264) restored the hash/source-verified candidate, installed it, and successfully attached to WebView2 using the guarded HKLM test policy. Real native defaults, the Minimal view, a live CPU reading and version display passed. The startup checkbox became checked, but no HKCU Run value appeared, so the test stopped before the remaining lifecycle checks. This verifies the CDP correction; it does not establish completed startup or uninstall validation.

[Issue #8](https://github.com/AlexProkopiouMaas/dashlet/issues/8) records the underlying scope problem: the plugin uses `auto-launch`'s default Dynamic mode, which tries HKLM first when elevated. The Windows IPC adapter now explicitly uses CurrentUser mode, quotes the executable path, and restricts disable to its owned HKCU entry. Legacy owned commands are recognized; foreign registrations are preserved. Local tests pass: 27 Rust tests, frontend test, Svelte check (zero diagnostics), production build and script syntax. The hosted UI check now verifies that HKLM is unchanged across startup toggles. A fresh build/runtime run is required because the application sources changed.

The user confirmed actual sign-in startup works for the currently installed candidate. This is user-observed evidence for that installed build; it does not claim runtime verification of the newly corrected source. The user authorized a disposable VM and chose a standard public Windows 11 ISO without evaluation registration. That image is downloaded and its published SHA-256 matches. After discovering that portable QEMU lacks TPM support, the user selected VirtualBox and authorized its host software/drivers. [VM setup](local-vm.md) and clean-guest validation remain incomplete. No host formatting or Windows-feature changes were performed.

## Clean Windows 11 guest result

The complete runtime-present installer lifecycle **passed** in a fresh Dashlet profile on a newly installed Windows 11 Home guest, build 26300.9457. The test ran without elevation using installer SHA-256 `939DEEEA1E4C02196A8DDE639D2986FD13C71D872913063BF598782FEE97E840` and harness commit `bab5390`. WebView2 was initially 152.0.4191.66 and automatically updated to 157.0.4341.42 before the successful final run. The guest has virtual TPM 2.0 and Secure Boot enabled, without hardware-check bypasses. [Guest setup and limitations](local-vm.md) records the environment.

Passed: per-user install/version/shortcut/startup-off defaults, actual first-run Minimal UI and live CPU reading, installed version, startup enable/disable through native IPC with HKLM unchanged, saved lock preference, Full view, 15 seconds of hidden `--autostart`, same-instance reveal with tool-window styles, user preferences retained across restart, and uninstall removing the executable/registration/shortcut while preserving the exact final settings file. Generated popup coordinates are allowed to re-anchor across views/restart; every user preference is compared. Raw [installer result](milestone-5-evidence/windows11-vm-installer.json), [UI result](milestone-5-evidence/windows11-vm-ui.json), [hardware evidence](milestone-5-evidence/windows11-vm-hardware.json), and app-only captures are retained. This is functional installation evidence, not a VM performance benchmark or a new sign-in test.

Hosted run [42471627626](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42471627626) also passed the 27-test source checks, release build, installed UI/startup (including elevated HKCU/HKLM scope), hidden startup and same-instance reveal. It stopped on the old byte-for-byte settings comparison when popup coordinates changed; it did not complete uninstall. The corrected comparison passed in the guest. A verified-candidate hosted retry can use that run's unchanged application tree without rebuilding it.

The clean Windows 11 guest's bundled WebView2 has `NoRemove=1`; it was not uninstalled and no registry-only absence simulation was used. Genuine runtime-absent validation was performed separately in a snapshot-protected Windows 10 clone, documented below and in [local VM validation](local-vm.md). The completed Windows 11 guest was shut down to stop consuming RAM and prevent further background disk growth.

## Final validation and limitations

- Hosted runtime-present validation passed in [run 42473428756](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42473428756). It reused the source/hash-verified installer from run 42471627626 (identical application tree `c1aaa2b203d1476831becd1f3f329b3af34e62ce`) and completed fresh install, real UI/startup enable/disable with HKLM unchanged, hidden startup, same-instance reveal, preferences and uninstall. This supplements the clean Windows 11 and genuine missing-runtime checks. Raw [installer result](milestone-5-evidence/hosted-run-42473428756-installer.json), [UI result](milestone-5-evidence/hosted-run-42473428756-ui.json) and [candidate provenance](milestone-5-evidence/hosted-run-42473428756-candidate-provenance.json) are retained. Source tests and compilation passed in the original build run; this retry intentionally did not repeat them.
- The installed candidate's actual sign-in launch is confirmed by the user. The corrected application's direct startup/lifecycle behavior passed in the clean Windows 11 guest; the user's enabled startup choice remains untouched on this PC.
- Genuine runtime-absent validation passed on the disposable clone: Microsoft's API returned `ERROR_FILE_NOT_FOUND` before setup; the process trace includes `MicrosoftEdgeWebview2Setup.exe` under the Dashlet NSIS installer; setup exited 0 and WebView2 157.0.4341.42 was detected afterward. The complete installed-app lifecycle passed. This was a clone of an existing Windows 10 installation, not a clean Windows 10 install or a Windows 10 support certification. Raw [bootstrapper](milestone-5-evidence/windows10-vm-bootstrapper.json), [installer](milestone-5-evidence/windows10-vm-installer.json), [UI](milestone-5-evidence/windows10-vm-ui.json) and screenshots are retained. The rollback snapshot was restored after the test.
- Keep the exact clean Windows 11 environment and remaining support limitations documented. Windows 10 and ARM64 support are not being declared by this milestone.
- PR #5 has been merged to `master`; v0.1.0 is published at [GitHub Releases](https://github.com/AlexProkopiouMaas/dashlet/releases/tag/v0.1.0).

## Installed-build resource smoke check

A 120.7-second read-only sample of the installed packaging build (executable SHA-256 `74AA8F8B84EAAD934EDC8FF96ACFCEBD4B6DB79EF54AD48270510DF551DB5DEB`) recorded 0.0379% average total-machine CPU and 410.78 MiB average process-tree working set, with a 412.38 MiB peak. Private bytes changed -2.73 MiB and handles +32. Visibility changed during normal user activity: 2 visible samples and 55 hidden samples. This is a **mixed session smoke sample**, not a controlled visible or hidden benchmark and not proof of long-duration stability. Window state and startup preference were left unchanged by the measurement. Raw CSV/summary are in the evidence directory.

Milestone 4's longer resource evidence remains in [its report](milestone-4.md). Milestone 5 is complete and merged. The v0.1.0 installer is unsigned, updates are manual, and Windows 10/ARM64 support is not claimed.
