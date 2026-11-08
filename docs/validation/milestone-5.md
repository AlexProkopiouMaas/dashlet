# Milestone 5 validation

Status: in progress; PR #5 stays draft. The user has only this PC. No formatting/reset, shared-runtime removal, display changes or Windows-feature changes are authorized or performed.

## Automated checks

From `dashlet/`, `npm test`, `npm run check` (zero errors/warnings), `npm run build`, and `cargo test --manifest-path src-tauri/Cargo.toml --lib` (24 tests) pass. The x64 per-user NSIS installer builds successfully in the ignored `src-tauri/target-m5` directory.

Original installed 0.1.0 candidate: `Dashlet_0.1.0_x64-setup.exe`, 1,705,186 bytes. SHA-256: `1722897AD82ADDD641608D34F3C88594AA34052FF01BD9BC913FDD7EDD1F5569`. It is unsigned; no in-app updater is configured.

The current-user startup correction at application commit `5b16f3f` built locally as a new 0.1.0 candidate: 1,702,380 bytes, SHA-256 `939DEEEA1E4C02196A8DDE639D2986FD13C71D872913063BF598782FEE97E840`. This build has not replaced the user's installed app and still requires installed-runtime verification. Hosted run [42469325392](https://github.com/AlexProkopiouMaas/dashlet/actions/runs/42469325392) passed source checks (27 Rust tests) and release compilation, then failed to download the NSIS tool archive (HTTP 504); no hosted installer/runtime result is claimed for that run.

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

## Remaining exit gates

- Complete the [opt-in hosted installer check](hosted-installer.md) after the harness correction. A successful Windows Server/WebView2-present check would add fresh-profile/installed-UI evidence; it does not replace clean Windows client or missing-runtime validation.
- The installed candidate's actual sign-in launch is confirmed by the user. Verify the corrected application's startup/lifecycle behavior; the user's enabled startup choice remains untouched on this PC.
- Finish clean Windows 11 setup and runtime-present installation checks, then obtain genuine runtime-absent/bootstrapper evidence. The downloaded image includes WebView2, so that download alone cannot close the absent-runtime gate. Do not alter the user's shared runtime to simulate absence.
- Record the exact clean Windows 11 environment and remaining support limitations. Windows 10 and ARM64 support are not being declared by this milestone.
- When all milestone work and required checks pass, present the result for the user's approval before merging PR #5 into `master`. PR review approval does not gate development or testing on the milestone branch.

## Installed-build resource smoke check

A 120.7-second read-only sample of the installed packaging build (executable SHA-256 `74AA8F8B84EAAD934EDC8FF96ACFCEBD4B6DB79EF54AD48270510DF551DB5DEB`) recorded 0.0379% average total-machine CPU and 410.78 MiB average process-tree working set, with a 412.38 MiB peak. Private bytes changed -2.73 MiB and handles +32. Visibility changed during normal user activity: 2 visible samples and 55 hidden samples. This is a **mixed session smoke sample**, not a controlled visible or hidden benchmark and not proof of long-duration stability. Window state and startup preference were left unchanged by the measurement. Raw CSV/summary are in the evidence directory.

Milestone 4's longer resource evidence remains in [its report](milestone-4.md). Milestone 5 remains incomplete and unmerged while its exit gates are open.
