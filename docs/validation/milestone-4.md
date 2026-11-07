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
| Startup/native identity | Final release startup: exactly one visible panel, tool-window=true, app-window=false, topmost=true. The user confirmed manual check 1 passed: shortcut, views, modes, taskbar exclusion and desktop dragging. Issue #3 remains open until merge. |
| Automated checks | 24 Rust tests and frontend drive-filter test pass; Svelte check has zero errors/warnings; frontend build and optimized Tauri build succeed. New regressions cover the root URL contract and stale readiness from a replaced document. |

## Remaining native checks

Perform these after resource measurements finish, using the normal release:

1. **Passed, user-confirmed:** Ctrl+Alt+D, Full/Minimal/Settings, popup/always-on-top/desktop modes, complete visible contents, taskbar exclusion and desktop dragging.
2. **Result pending:** reopen after changing the output while Dashlet is hidden and confirm its slider/mute reflect the new output. Visible output changes and headphone connection were already verified above; no further output changes are made during the user's active Sound Settings session.
3. **Not yet performed, user-confirmed:** sleep and resume Windows with Dashlet open. Verify live CPU/RAM updates, accessible window position, media/audio controls and shortcut. History must not bridge a long sleep with old samples.
4. **Failed; fix built, retest pending (issue #4):** the replacement displayed a 404 page and moved. Native bounds were `(156,156)-(676,1056)` despite saved position `(2040,0)`. Recovery now uses the same root URL as normal startup and stays hidden until the dashboard restores settings, fits contents and restores position. Test the rebuilt release with Explorer restart and confirm dashboard, controls, tray/shortcut and saved placement.

No Windows display settings are changed by the agent. Monitor removal, display scaling and desktop dragging were directly verified by the user in Milestone 3; the corresponding geometry regressions still pass. Actual new display transitions are not claimed for Milestone 4.

Issues #2, #3 and #4 remain open until the milestone PR merges. There is no configured GitHub Actions workflow in this repository; the local check results and native evidence are the current gate. The 20-minute resource evidence above predates the isolated recovery fix; current-release regression sampling is still to be checked.

End-of-run state: one normal release instance is running in the user's restored popup mode with Ctrl+Alt+D, green tint and 95% opacity. Native inspection reports tool-window=true, app-window=false, topmost=false; the popup is hidden and ready to open from its tray icon. No UI-test flags or dev server remain. The temporary Calculator helper was already closed externally; the user's Sound Settings window was left alone.
