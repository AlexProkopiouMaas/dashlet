# Dashlet implementation plan

## Product

Build a polished personal Windows utility that opens a compact dashboard from the system tray. The entire dashboard can be pinned to the desktop or placed above other windows. Linux follows after the Windows release.

Confirmed first-release scope:
- CPU total usage and recent history.
- RAM used/total with a usage bar.
- Free/total disk space and usage bars for selected drives.
- Master volume slider and mute.
- Active Windows media session: title/artist when available, play/pause and next.
- Recycle bin: open and empty, with confirmation before emptying.
- Show/hide and reorder sections; choose displayed drives.
- Compact dark appearance, customizable tint and background opacity.
- Installer, optional start at login, saved settings, manual updates.

## Recommended implementation

Start with Tauri 2, Rust, Svelte, and TypeScript. Rust owns monitoring, native controls, window behavior, and settings; the frontend renders the dashboard. Tauri uses platform webviews and supports tray icons and window configuration. This is a pragmatic starting point for Windows and later Linux, with actual resource use measured before committing to the full UI.

Use native Windows APIs through Rust for master audio, Windows media sessions, and recycle bin actions. Use a maintained system-information library for CPU, RAM, and disks after checking its measurement semantics. Avoid spawning PowerShell or command-line utilities for repeated sampling.

Keep platform adapters separate from the frontend and shared application logic. Future Linux adapters will provide monitoring, audio, media, and trash integration. Linux desktop pinning needs a separate feasibility check for each supported desktop environment/display server.

## Interaction design

- Tray click toggles the popup near the tray icon, constrained to the monitor work area.
- An unpinned popup dismisses on outside click or Escape, except while an owned dialog is open.
- A pin control converts the same panel into a persistent window. Unpinning restores popup behavior.
- Pinned mode offers desktop or always-on-top behavior, dragging, and a position lock.
- Tray menu offers Show, Settings, and Quit. When pinned, Show reveals the existing panel rather than creating a duplicate.
- Settings provide section visibility/order, drive selection, tint, background opacity, window mode, position lock, and start at login.
- Opacity affects the panel background so text and controls stay readable.
- Persist settings and window placement; recover an off-screen panel when monitor arrangements change.
- Initial design assumption: roughly 320 px wide, CPU history covering 60 seconds, and a sensible minimum background opacity. Refine during visual implementation.

## Delivery sequence

### 1. Prove native integration and window behavior

Create the app shell and tray icon. Verify CPU/RAM/disk collection, volume/mute, active media control, and recycle bin actions in a minimal interface. Prototype transparency, popup placement, desktop mode, and always-on-top mode before building the full dashboard.

Desktop mode must explicitly be checked against Show Desktop, Explorer restarts, virtual desktops, and ordinary window focus. A normal non-topmost window alone does not establish desktop-widget behavior. If reliable desktop integration requires shell-specific work, resolve the approach during this milestone and document the supported behavior.

Exit criterion: native features and both pinned modes demonstrated on the target Windows machine; record baseline CPU and total process-tree memory use.

Current runtime notes (2026-11-01):
- CPU total was corrected after comparing against Task Manager; the prior system-information usage value was under-reporting on this machine. Recent readings were in the same general range as Windows' processor counter.
- Desktop mode attached the Dashlet window as a visible child of the shell's WorkerW surface. Show Desktop left the panel visible on the desktop.
- Final release resource samples: 7 Dashlet/WebView2 processes, about 419 MiB combined working set (48 MiB for Dashlet itself). Five-second samples averaged 0.72% of total machine CPU with the panel visible and 0.38% after it was dismissed. Earlier samples were 381 MiB and below the Windows process CPU counter's measurable resolution. These are point-in-time readings, not a sustained-use assessment.
- Tray popup prototype: the release window is borderless, transparent-configured, dark and translucent in the frontend, and starts at the lower-right of the primary monitor work area. Runtime bounds were 2182,774–2552,1384 within 0,0–2560,1392. The tray event repositions it against the clicked tray icon and clamps it to that monitor's work area. Outside-focus dismissal was exercised by opening the Recycle Bin from Dashlet; the popup hid while the Recycle Bin window opened.
- Virtual-desktop smoke check: the Dashlet process remained responsive while a temporary virtual desktop was created and removed. The WorkerW child was visible and reported on the current desktop, though a child window's desktop GUID is zero; visual behavior across desktop switches remains a limitation of this check.
- Focus check: while T3 Code was foreground, Windows still reported Dashlet visible. This confirms the desktop panel did not force itself over the focused app during that check.
- Explorer restart recovery was verified on the release build. Restarting Explorer destroyed the original panel HWND; the still-running Dashlet process recreated a visible Tauri window attached to WorkerW within about eight seconds. The two Explorer folders that had been open were restored afterward. A transient This PC window was closed.
- Recycle-bin actions were verified. Dashlet's Open button opened `Recycle Bin - File Explorer`; that temporary window was closed afterward. For Empty, a 66-byte assistant-created probe was moved to the bin, Dashlet displayed `Permanently delete 1 item(s) from the Recycle Bin? This cannot be undone.`, and Escape canceled the dialog before the native empty command was called. Explorer restored the probe to `%LOCALAPPDATA%\\Temp\\Dashlet-M1-Recycle-Bin-Probe.txt`; the bin returned to 0 items and Dashlet showed 0 after refresh. Both original Explorer folder windows remain open in their original locations.
- Milestone 1 exit criteria are met on this Windows machine: monitoring and native controls are present; desktop and always-on-top modes were previously demonstrated; desktop Show Desktop, Explorer restart recovery, virtual desktop smoke behavior, focus behavior, and release resource samples are recorded above. The installer, saved customization, tint/opacity controls, and Linux support remain in later milestones.

### 2. Build the dashboard

Implement the compact dark panel with CPU sparkline, RAM bar, drive rows, volume controls, media controls, and recycle bin actions. Handle loading, absent media sessions, unavailable metadata, unsupported media commands, disconnected drives, and native API failures clearly.

Progress (2026-11-01):
- The default-minimal panel now includes CPU history, RAM usage, all detected drive rows, master volume/mute, media transport, recycle-bin actions, and popup/pin controls. Media transport is disabled when Windows reports no active session; missing track metadata has a readable fallback.
- Media commands now surface Windows' unsupported-control response. Operation errors remain visible until dismissed instead of being cleared by the next periodic status refresh. Recycle-bin confirmation state resets even when the dialog is canceled or fails.
- The media status probe distinguishes an empty Windows session list from a failure to query media status, so native API errors are no longer mislabeled as an absent session.
- Removed development-facing labels from the full panel and added an explicit empty-drive state.
- Resizing from compact to full previously triggered the popup's focus-loss dismissal and left the larger panel partly off-screen. Resize transitions now suppress that dismissal briefly and re-clamp the popup to its current monitor. Runtime verification confirmed compact-to-full-to-compact transitions stay visible and the full panel remains on-screen.
- Validation: `npm run check` reported 0 errors and 0 warnings; `npm run build`, Windows `cargo check`, and a Tauri dev rebuild succeeded. Runtime showed live CPU/RAM/six-drive data; master mute/unmute worked and was restored to 30% unmuted. An empty Recycle Bin correctly disabled the Empty control.
- Active media transport was verified in the Dashlet WebView using a one-second silent test session. Windows reported its title and `msedgewebview2.exe` source; the dashboard's play/pause button visibly toggled the test session between playing and paused, and Next triggered the registered next-track handler. The silent session was stopped and all test-only UI code was removed afterward.
- Recycle-bin confirmation was not repeated in Milestone 2 because the bin was empty; the Milestone 1 check above verified that the prompt appears and Escape cancels before the native empty operation.

Milestone 2 exit criterion met: all six essentials work with real system data and actions, and confirmation is required before a recycle bin empty request is issued.

### 3. Add customization and persistence

Implement pin/unpin, desktop/always-on-top selection, drag/lock, section toggles/reordering, drive selection, tint and opacity. Save settings locally using a versioned format and atomic writes. Restore position safely and provide reset-to-defaults.

Exit criterion: customization survives restart; the panel remains accessible after monitor removal and DPI changes.

Progress (2026-11-06):
- Added versioned local settings for section order/visibility, drive selection, tint, opacity, pin mode, position lock, and panel position. Settings are written through a temporary file and restored on startup; off-screen positions and pinned resizes are clamped to the connected monitor work area.
- Tray popup placement uses the clicked tray icon and its monitor work area. Minimal/full resizing preserves that tray anchor, fits the window to rendered content, and clamps size to the work area. The default popup is shorter, and the settings view does not create a scroll area.
- Moved Desktop and Always-on-top controls into the header beside Settings and Minimal/Full, with matching compact button sizing.
- Drive selection now has an explicit “all detected drives” mode and custom per-drive selection, including the ability to show none; version 1 saved selections migrate to version 2.
- Moved play/pause and next beside the master volume slider and mute control. Replaced the browser confirmation prompt with a styled in-panel confirmation that still requires an explicit Empty action.
- Tightened those interactions after review: the volume and transport controls now stay on one row, switching from all drives to custom selection starts with none selected, and the confirmation uses a controlled alert-dialog overlay rather than browser-native dialog sizing.
- Ordered the audio row as play/pause, next track, volume slider, then mute, and removed the numeric volume label.
- Fixed desktop widget movement: attachment now preserves the current screen position instead of forcing `(40, 40)`, drag requests are converted from screen coordinates into the desktop parent’s client coordinates, saved positions are restored after pinning, and pointer deltas account for DPI scaling.
- Fixed the drag start lifecycle as well: mouse capture now happens before the asynchronous position lookup, and position updates are serialized so the final location is persisted after release.
- Expanded the settings write test to round-trip desktop mode and saved screen coordinates, in addition to replacing the settings file.
- Added a remaining-monitor regression case: a saved position on a disconnected display clamps back into the connected display’s work area.
- The confirmation overlay now uses an accessible alert-dialog element. `npm run check` reports 0 errors and 0 warnings; Windows `cargo check` and `npm run build` succeed.
- Six focused Windows Rust tests cover v1 selection migration, preserving an empty custom drive selection, clamping within a negative-origin work area, restoring an off-screen saved position to a remaining monitor, keeping an oversized panel's origin visible, and round-tripping saved settings atomically.
- Runtime exit checks remain pending: compare popup/Minimal/Full bounds with the mouse; inspect confirmation and drive selection; confirm customization after restart; verify recovery after monitor removal and DPI changes. Computer Use does not return Dashlet as a targetable window after launch, even with pinned-mode and debug keep-open settings, so those interactions remain unobserved.
- Follow-up to the reported `0xffffffff` dev-run exit: a fresh `npm run tauri dev` instance stayed alive during the recheck, and Windows Application Error/Windows Error Reporting logs contained no matching Dashlet crash event. The reported exit is not reproduced as a code-level crash yet.
- Follow-up to the unresponsive desktop panel report: pin state is now set before focus-changing pin operations, and delayed focus-loss dismissal rechecks pinned/dialog/suppression state before hiding. Added a regression test for a stale focus-loss event arriving after pinning. All seven focused Windows Rust tests pass; `npm run check` reports 0 errors and 0 warnings. A fresh dev instance is running and responding.
- Hardened header dragging against a fast press-and-drag: pointer movement is retained while the initial native-position lookup is pending, including release before that lookup finishes. `npm run check`, `npm run build`, and Windows `cargo check` pass after this change. Direct mouse validation remains pending because Computer Use does not expose Dashlet's desktop child window.
- Diagnosed the desktop-pin freeze with a native hit test: the original WorkerW host was disabled, so Windows hit-testing returned the shell even though Dashlet and its WebView were responsive. Desktop-host selection now prefers an enabled WorkerW and falls back to enabled Progman when Windows exposes only a disabled WorkerW. On this machine, the debug probe confirmed Progman and Dashlet are enabled and a point at the panel center resolves inside the Dashlet window. The temporary probe was removed. Follow-up settings reads now show popup mode and a persisted position changing from `(2040, 22)` to `(1920, 861)`, evidence that mode/position state is being written after the desktop-pin correction; neither UI automation surface enumerates the panel for direct mouse observation.
- Restarted the dev app with saved popup mode and position `(1920, 861)`. The new process came up responsive, and the settings file retained the mode and coordinates after restart. This verifies persistence of the currently saved mode and location; visual restoration remains unobserved because the native panel is not enumerable to Computer Use.
- After the latest rebuild/restart, the live settings changed to desktop mode with position `(1874, 742)` while Dashlet remained responsive. This is evidence that desktop mode and a new panel location were saved after startup, though Computer Use still cannot observe the mouse gesture itself.
- The desktop watchdog now only searches for an enabled host; it no longer sends Explorer's WorkerW creation message on every two-second pass. Rust tests still pass after this change, and the Tauri dev rebuild succeeds.
- Follow-up to the pinned-panel feedback: tray clicks are debounced to suppress duplicate rapid toggles, pinning reapplies the captured screen position through work-area clamping, and the header advertises dragging only for an unlocked pinned panel. The app window is marked skip-taskbar in both Tauri config and runtime styles; a live Win32 check showed `WS_EX_TOOLWINDOW` set and `WS_EX_APPWINDOW` clear. Svelte diagnostics and all seven focused Rust tests pass. Direct visual/mouse checks remain unavailable because the native window is still omitted from Computer Use's window list.
- Applied the selected tint to range controls and checkboxes throughout the settings view and media row; styled the color swatch to match. `npm run check` reports 0 errors and 0 warnings.
- A debug-only UI test switch (`DASHLET_UI_TEST_WINDOW=1`) exposes the window to computer-use automation; without it, the normal window remains a tool window and skip-taskbar. Used it to visually inspect the live desktop panel and settings screen, including tint, opacity, all six drives, and every section control. The Lock position checkbox responded, and the live panel continued updating while another app was foreground. The automation could not reliably finish a drag or unpin action because its native-window reference became stale during the desktop-parented transition (`window bounds changed` / `unknown screenshotId`).
- After the UI smoke check, stopped the test-mode process, restored the saved user configuration (pink tint, 95% opacity, all drives, unlocked popup at its previous position), and restarted one normal dev instance without the UI-test environment variable. Confirmed the saved settings load correctly and the normal window has `WS_EX_TOOLWINDOW` set with `WS_EX_APPWINDOW` clear.
- Closed the monitor/DPI recovery gap in the implementation: pinned desktop and always-on-top panels now re-clamp to an available monitor work area every two seconds, shrink if their physical size exceeds that work area, and re-clamp shortly after a DPI scale-factor change. Added a regression test for work-area sizing at 100%, 125%, 150%, and 200% scale. `cargo check`, all nine focused Rust tests, `npm run check`, and `npm run build` pass. The rebuilt normal dev process is responsive in popup mode and has tool-window styles with the app-window style cleared. Physical monitor removal and DPI switching still need a direct Windows runtime exercise, as does direct mouse verification of drag/unpin behavior.
- Fixed UI text/buttons peeking through the transparent popup's rounded corners by clipping panel contents to its border radius. Confirmed the live popup has clean corners after hot reload; Svelte check, production build, and `git diff --check` pass. Restarted one normal dev instance without UI-test flags.
- Runtime recheck (2026-11-07): In the live always-on-top window, an unlocked header drag changed the saved location from `(2032,742)` to `(2040,802)`; the x coordinate clamped at the work-area edge. With Lock position enabled, a repeat drag left the saved position unchanged at `(2040,671)`. Toggling Minimal/Full preserved the saved origin. Always-on-top returned to popup at `(2182,989)`, and pinning popup to desktop visibly placed the panel on the wallpaper; unpinning returned it to the popup. The desktop child remained responsive and accessible by its existing CUA binding, but CUA drag attempts did not change its saved position, so direct desktop-mode dragging is still unverified.
- Windows currently reports two active displays: primary `2560x1440` with a `2560x1392` work area, and a left-side `-1920,121` display with a `1920x1032` work area. All nine Rust tests pass, including the simulated remaining-monitor clamp and logical sizing at 100%, 125%, 150%, and 200%. I did not change Windows display settings; physical display removal and a live DPI scale change remain unverified.
- Restored the user's saved settings after the UI run (pink tint, 95% opacity, all drives, popup mode, unlocked, position `(2182,989)`), stopped the UI-test instance, and restarted one normal dev instance without test flags. The process responds and the settings file matches the restored values.
- Startup recovery probe (2026-11-07): launched with an off-screen saved location `(5000,1000)` while leaving both displays connected. Dashlet opened visibly at the primary work-area edge `(2040,742)`; startup now writes the clamped coordinates back to the settings file, so stale off-screen coordinates do not repeat after later restarts. Restored the original user settings afterward.
- After the startup-sanitization change, `npm run check`, `npm run build`, `cargo test --lib` (9/9), and `git diff --check` pass. The normal dev app is running with the original popup settings and no UI-test flags. Live display scaling changes, physical monitor removal, and direct desktop-child drag remain outstanding runtime checks.
- Popup rendering follow-up (2026-11-07): Windows can retain copied pixels when moving the transparent popup after a native frame change. Popup positioning now requests `SWP_NOCOPYBITS` and explicitly redraws the frame, client area, and child surfaces after style or position changes. `cargo check` and `git diff --check` pass; confirm visually after the next normal app launch.
- Rendering diagnosis and live verification (2026-11-07): native enumeration found one visible Dashlet application window. The CSS painted a viewport background behind a narrower panel, creating two outlines; the background now belongs to a full-width panel. Tao also regenerates caption styles from cached flags during state changes, so a window-thread subclass now strips caption/resize styles on `WM_STYLECHANGING`. Native resizing is disabled in every window creation path. A regression check covers restored frame flags while preserving child/popup mode.
- Live popup Full view, desktop pinning, and return to compact popup now show one clean surface. Explicit content fitting after startup and pin/unpin removes the empty rectangle that was observed below an already-full desktop panel. All 11 Rust tests pass, Svelte reports zero diagnostics, the frontend production build succeeds, and `git diff --check` passes. Direct desktop-child dragging, live DPI changes, and physical monitor removal still require runtime evidence before declaring Milestone 3 complete.
- End-of-run state: the UI-test session was stopped and the original saved popup configuration restored. One normal dev instance is responsive; its native style has no caption or resize frame, `WS_EX_TOOLWINDOW` is set, and `WS_EX_APPWINDOW` is clear.
- Further native-frame fix: the first window stays hidden until borderless setup finishes. Its subclass suppresses `WM_NCPAINT` and passes activation through with native frame painting disabled, retaining Tao's focus handling. Fresh-start and post-reset captures no longer show the faint caption strip. All 11 Rust tests pass after this change.
- Persistence exit audit (2026-11-07): used the live settings controls to hide CPU, move Memory before CPU, select only detected D:, and set opacity to 80%. The saved JSON contained those exact choices, and a full app restart reproduced them visually. Reset restored CPU-first ordering, every section and drive, blue tint, 95% opacity, unlocked compact popup. The attempted automation value change on the native color input did not change tint; previously saved pink tint was visibly restored on startup.
- Desktop movement exit audit: the user directly confirmed that the desktop header drags correctly. A native probe confirmed both panel and shell host are enabled and header hit testing lands inside Dashlet. After the final drag, desktop mode and `(1990,849)` were saved; a full restart restored the visible panel to exact native bounds `(1990,849)-(2510,1380)`, within the work area.
- The user explicitly requested leaving Windows display settings alone. Monitor removal and live scale changes are therefore still unverified; the passing removed-monitor and 100/125/150/200% geometry simulations cover the recovery calculations, not actual Windows display transitions. Milestone 3 is not declared complete while that exit-criterion evidence remains missing.
- Final display audit: `GetScaleFactorForMonitor` reports 100% for both connected displays, so moving between them cannot exercise a DPI transition. The normal Dashlet process remains responsive and the worktree passes `git diff --check`. The remaining actual monitor-removal/DPI exit checks require an external display transition or authorization to change display settings; the goal is blocked on that evidence, with the user's no-display-settings-change instruction preserved.
- Secondary-edge failure reported by the user: dragging beyond the secondary monitor's outside edge made the panel disappear, preventing the scaling check. Native inspection found the panel still alive at `(0,861)-(520,1392)` on the primary monitor, with an enabled Progman parent spanning both monitors. The cause was monitor selection falling back to primary whenever the proposed drag origin lay outside all displays. Selection now uses the nearest monitor bounds, so an outward drag clamps to that same monitor's edge. Two regression tests cover the negative-origin outer edge, monitor gaps, and extreme coordinates; all 13 Rust tests pass, as do Svelte diagnostics, the frontend build, and `git diff --check`.
- Added an explicit tray-menu action, `Recover panel as popup`, which returns the existing panel to a focused compact popup and saves popup mode. It also closes settings during recovery. Managed `recovered-*` windows now receive the same core capabilities as `main`, allowing recovery events after an Explorer-created window replacement. The user's panel was restored to the visible primary tray popup for an edge retest. Actual edge behavior after this fix and the new tray recovery action still need runtime confirmation.
- User retest confirmed both fixes: dragging beyond the secondary monitor's outer edge keeps the panel visible, and `Recover panel as popup` returns a pinned panel to a visible compact popup. These checks close the reported disappearance regression. Actual monitor disconnection and display scaling remain separate outstanding exit checks.
- Display transition results from the user: powering the secondary monitor off moved Dashlet onto the remaining active monitor. Powering it back on shifted the panel toward the returning monitor, but it remained accessible on the continuously active monitor; the user accepted that behavior. This verifies accessibility through the tested monitor power transition. Scaling kept functions working but clipped every view to its upper portion, so the scaling exit criterion failed.
- DPI clipping correction: native panel dimensions now use explicit physical pixels derived from WebView `devicePixelRatio`, rather than relying on the desktop-parented native window's cached DPI. Both dimensions are refitted on browser resize or resolution changes. The full, untransformed content height is measured, and a uniform content fit keeps every control visible if the work area is smaller than the requested scaled panel. Two additional tests cover all three view sizes at 100/125/150/200% and settings at 200% in the smaller work area. All 15 Rust tests, Svelte diagnostics, frontend production build, and `git diff --check` pass. The native dev rebuild is responsive; a real scaling retest is still pending.
- The user's scaling retest passed: Minimal, Full, and Settings are all fully visible without scrolling or clipped controls. The user then found minimal desktop dragging did not work. Hiding both header text elements left the empty drag handle with zero height; it now retains a stretched 30 CSS-pixel drag region. Svelte diagnostics, frontend production build, and `git diff --check` pass after this CSS fix. The app is responsive and the minimal desktop drag retest is pending.
- The user confirmed minimal desktop dragging works after the header fix. A further visual report identified black square pixels behind the CSS rounded corners in desktop mode. The native panel now receives a matching rounded window region, updated with content size, DPI, and the work-area fit scale. Equal regions are not reapplied, and GDI region ownership is handled explicitly. All 15 Rust tests pass. A live native probe on the rebuilt `520x531` panel reports a complex region excluding all four outside corners and including the center; the user's visual corner retest is pending.

Milestone 3 exit criterion met (2026-11-07): customization survives restart; pin/unpin, desktop/always-on-top, drag/lock, section order/visibility, drive selection, tint/opacity, versioned atomic settings, reset, and safe position recovery are verified. The user's monitor power-transition test preserved accessibility, scaling retests passed in Minimal/Full/Settings, minimal desktop dragging passed, and the final native corner retest confirmed clean corners in both views. Automated validation: all 15 Rust tests pass, Svelte diagnostics report zero errors/warnings, the frontend production build succeeds, and `git diff --check` passes. Display settings were changed only by the user during manual verification.

### 4. Optimize and validate

Sample CPU/RAM about once per second and retain a bounded 60-second CPU history. Refresh disk space less often, initially every 15 seconds. Subscribe to audio/media changes where available. Pause rendering when hidden; retain only lightweight CPU history collection if needed for immediate reopening. Stop work for disabled sections. Reassess polling after measurements.

Measure release builds including WebView subprocesses, with the panel hidden and visible. Initial CPU goal: below 1% average of total machine capacity at idle on the target PC; this is a target to validate, not a promise. Establish a memory budget from milestone 1 measurements before adding the full UI.

Validate monitoring against Windows tools allowing for different sampling windows. Test media app changes, audio device changes, empty/nonempty bin, sleep/resume, multiple monitors, DPI scaling, Explorer restart, startup, and repeated opening/pinning. Add focused tests for settings migration, drive filtering, history bounds, and native command error handling. Check keyboard operation, focus, control labels, and readable contrast.

Exit criterion: functional checks pass and resource measurements show no sustained growth during extended use.

### 5. Package the personal release

Create a Windows installer, optional start-at-login behavior, single-instance handling, app version display, and a manual update process that retains settings. Check install, upgrade, uninstall, and first-run behavior on a clean Windows environment, including WebView runtime availability.

Exit criterion: installable Windows build with documented supported OS versions, known limitations, and measured resource use.

## Roadmap

1. Audio output device selection and per-app volume mixer.
2. Linux support using platform adapters; validate desktop/tray behavior per desktop environment.
3. Optional later additions: network upload/download, GPU/temperature monitoring, and richer themes. These are proposals rather than confirmed requirements.

## Sources checked

- Tauri overview: https://v2.tauri.app/start/
- Tauri tray support: https://v2.tauri.app/learn/system-tray/
- Tauri window API: https://v2.tauri.app/reference/javascript/api/namespacewebviewwindow/
- Windows media session API: https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager
