# Milestone 4 validation

Status: in progress. PR #1 stays draft until the remaining checks pass.

## Target environment and budgets

- Windows 11 Home, build 26300; Intel Core i9-10850K, 10 cores / 20 logical processors; 31.9 GiB RAM.
- Normal optimized Tauri release, without UI-test environment flags; all four sections and all four currently detected drives enabled.
- Initial CPU target: less than 1% average of total machine CPU capacity at idle, including all WebView descendants.
- Working-set budget on this PC: 500 MiB for the complete process tree, based on the previously observed 419–440 MiB release footprint. Private bytes and handle trends are reported separately.
- These are measurements and budgets for this machine, not minimum system requirements or guarantees for other PCs.

## Reproducible resource checks

`scripts/measure-resources.ps1` discovers the selected Dashlet PID and its WebView descendants, computes CPU-time deltas normalized by logical processor count, and records working set, private bytes, handles, process count, and native panel visibility. CSV samples are saved incrementally. Summary files identify the executable by SHA-256. The first 30 seconds are excluded from steady averages in an extended run.

Run the visible check with the full panel pinned always-on-top. Then hide the same process with the global shortcut and repeat the hidden check. Do not compile during sampling. Verify the steady visibility counts rather than inferring visibility from the saved mode.

```powershell
& .\scripts\measure-resources.ps1 -RootProcessId <DashletPID> -OutputDirectory <results> -Label visible -DurationSeconds 600
```

On a machine whose script execution policy blocks local scripts, invoke the trusted file contents with `& ([scriptblock]::Create([IO.File]::ReadAllText(<absolute-script-path>)))` and the same parameters. Do not change execution policy for this check.

The measured app source is commit `9b1fcd4`; executable SHA-256 is `8212664CD0131078E8887835D6D14BBED7C77648189A93E39DA606E8A95191AC`.

| Metric | Visible, 10 minutes | Hidden, 10 minutes |
| --- | ---: | ---: |
| Average total-machine CPU | 0.8350% | 0.0042% |
| Peak sampled CPU | 2.2928% | 0.1118% |
| Average working set | 411.68 MiB | 413.04 MiB |
| Peak working set | 431.12 MiB | 415.45 MiB |
| Private-byte change, first/last five steady samples | +3.80 MiB | -0.04 MiB |
| Handle change, first/last five steady samples | -41.4 | -16.0 |
| Native visibility in steady samples | 272 visible / 0 hidden | 0 visible / 272 hidden |

Both runs stayed within the average CPU and working-set budgets, with seven processes throughout. Private memory settled: means for successive visible two-minute windows from minute 4 onward were 207.18, 207.12 and 207.19 MiB. The visible steady sample range was 203.51–214.20 MiB; the following hidden run ended with essentially unchanged private bytes and fewer handles. No sustained growth was observed in this roughly 20-minute session. This does not rule out every long-duration or interaction-specific leak.

Raw evidence: [visible CSV](milestone-4-resources/optimized-visible-10min.csv), [visible summary](milestone-4-resources/optimized-visible-10min-summary.json), [hidden CSV](milestone-4-resources/optimized-hidden-10min.csv), and [hidden summary](milestone-4-resources/optimized-hidden-10min-summary.json).

After the Explorer-recovery fix, a 120-second visible release smoke sample (executable SHA-256 `528842BBEEB0DC288020A0B40C8A21FB98C920A77BF73E5D4C7D5EF1EED8E6D9`) recorded 0.1843% average CPU, 0.3705% peak CPU, 405.73 MiB average working set, 408.72 MiB peak working set, +0.80 MiB private bytes, and +3.2 handles. All 57 samples had exactly one visible panel. This shorter regression sample does not replace the ten-minute measurements above. The attempted hidden sample contained 29 visible and 22 hidden samples out of 51; it is not a valid hidden-state measurement and must not be used to claim hidden resource usage. See [visible smoke CSV](milestone-4-resources/recovery-fix-visible-2min.csv), [visible summary](milestone-4-resources/recovery-fix-visible-2min-summary.json), [inconsistent-visibility CSV](milestone-4-resources/recovery-fix-hidden-2min.csv), and [inconsistent-visibility summary](milestone-4-resources/recovery-fix-hidden-2min-summary.json).

The earlier Milestone 3 baseline did not record visibility per sample and was collected with different connected drives/media state, so it cannot establish a controlled percentage improvement over the final release.

## Completed checks

| Requirement | Evidence |
| --- | --- |
| CPU history bounded to recent 60 seconds | Rust regression covers 120 samples and a long resume gap; native sampler keeps at most 60 entries. |
| Slow disk/bin refresh; disabled sections | Rust tests cover the 15-second boundary and native interest mask; review confirms hidden reads/render events are gated. |
| Drive filtering and migration | Frontend test covers all/new drives, no selected drives, disconnected saved drives and duplicates; Rust tests cover v1 migration and explicit empty selection. |
| Native command rejection | Invalid media command test returns an error before native transport execution. |
| Global shortcut | Default hide/show from another app, replacement conflict preserving old key, startup conflict/retry, unrelated saved settings, invalid key, blank disable, and restart persistence verified live. Ten consecutive normal-window toggles retained the same HWND and tray-only styles. |
| External updates | Silent native media session appeared/disappeared; native external volume change moved slider to 20% and restoration returned it to the original 30%. No media session correctly disables transport. |
| Audio device / real media session changes | Windows Sound Settings switched output from the monitor to Realtek speakers; newly connected headphones then became the default at 25%. Dashlet's slider followed the current native endpoint and a real media session appeared correctly. User activity was detected in Sound Settings, so further input there stopped; the latest headphone selection was preserved. |
| Keyboard and confirmation | Visible Tab ring, Space activation of Settings, confirmation Tab loop, Escape cancellation and focus restoration verified. Temporary bin probe restored intact; Empty was never confirmed. |
| Startup/native identity | Final release startup: exactly one visible panel, tool-window=true, app-window=false, topmost=true. The user confirmed manual check 1 passed: shortcut, views, modes, taskbar exclusion and desktop dragging. After Explorer restarted, the replacement loaded the dashboard and controls in 2.23 seconds, restored exact bounds `(1834,742)-(2354,1217)`, and remained responsive with tool-window=true and app-window=false. Ctrl+Alt+D hid and restored the same HWND. Issue #3 remains open until merge. |
| Automated checks | 24 Rust tests and frontend drive-filter test pass; Svelte check has zero errors/warnings; frontend build and optimized Tauri build succeed. New regressions cover the root URL contract and stale readiness from a replaced document. |

## Remaining native checks

Perform these after resource measurements finish, using the normal release:

1. **Passed, user-confirmed:** Ctrl+Alt+D, Full/Minimal/Settings, popup/always-on-top/desktop modes, complete visible contents, taskbar exclusion and desktop dragging.
2. **Pending:** reopen after changing the output while Dashlet is hidden and confirm its slider/mute reflect the new output. Visible output changes and headphone connection were already verified above. Sound Settings was left untouched when it became unresponsive; no audio routing changes were made for this check.
3. **Passed, user-reported:** after sleeping and resuming Windows with Dashlet open, the user confirmed RAM/CPU monitoring and media controls behaved as expected, and they could change window opacity in Settings. CPU-history expiry across the sleep gap, audio controls, position and shortcut were not separately inspected or measured.
4. **Passed on the rebuilt release (issue #4):** after opening the previously hidden popup and pinning it to the desktop, restart Explorer with no folder windows open. The old panel HWND was replaced; within 2.23 seconds exactly one new panel was visible, the dashboard and CPU/memory/drive/media/audio/bin controls were present (not a 404), bounds exactly matched the saved `(1834,742)` position and `520x475` size, and the process remained responsive. The replacement retained tray-only native styles (`tool-window=true`, `app-window=false`). Ctrl+Alt+D hid and restored the same HWND; the panel was then returned to popup mode and hidden. The original failure and native bounds `(156,156)-(676,1056)` versus saved `(2040,0)` are recorded in issue #4.

No Windows display settings are changed by the agent. Monitor removal, display scaling and desktop dragging were directly verified by the user in Milestone 3; the corresponding geometry regressions still pass. Actual new display transitions are not claimed for Milestone 4.

Issues #2, #3 and #4 remain open until the milestone PR merges. There is no configured GitHub Actions workflow in this repository; the local check results and native evidence are the current gate. The 20-minute resource run predates the isolated recovery fix. A two-minute visible smoke run on the fixed executable is recorded above; the attempted hidden run had inconsistent visibility and is not valid hidden-state evidence.

The earlier verification session ended with one normal release instance in hidden popup mode, Ctrl+Alt+D, green tint and 95% opacity, with no UI-test flags or dev server. During this follow-up, panel visibility and settings changed while the resource sampler was running, so the hidden sample is invalid. At the final inspection the responsive release was in popup mode, visible at `(1909,662)` with bounds `370x730`, and retained tool-window=true/app-window=false. This observed state was left untouched because the live session may be in use. Sound Settings was still present but unresponsive; no audio or display settings were changed.
