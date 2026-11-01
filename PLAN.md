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
