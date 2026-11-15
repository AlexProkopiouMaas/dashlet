<img src="dashlet/src-tauri/dashlet-logo.svg" width="64" height="64" alt="Dashlet logo">

# Dashlet

A compact Windows system dashboard that opens from the tray and can be pinned to the desktop or kept above other windows. Built with Rust, Tauri 2, Svelte and TypeScript.

**Release status:** [Dashlet v0.2.3](https://github.com/AlexProkopiouMaas/dashlet/releases/tag/v0.2.3) is the current Windows 11 x64 release. The repository and release are private, so GitHub access is required to download it. Install and lifecycle checks passed on a clean Windows 11 VM. The missing-WebView2 bootstrapper path also passed in a snapshot-protected clone of an existing Windows 10 installation; that does not certify Windows 10 support. See the [release validation report](docs/validation/milestone-5.md) for the evidence and remaining limitations.

## A look at the app

| Minimal popup — the default | Full panel |
| :---: | :---: |
| <img src="docs/images/dashlet-minimal.png" width="330" alt="Minimal Dashlet dashboard with sample CPU, memory, drive-space and media controls"> | <img src="docs/images/dashlet-full.png" width="460" alt="Full Dashlet dashboard showing the same sample metrics and controls"> |

These images render the actual app UI with **synthetic data**. Drive labels, metrics and media metadata are examples; no personal drive names, desktop background, taskbar or other installed-app icons are included.

<details>
<summary>Settings preview</summary>

<img src="docs/images/dashlet-settings.png" width="480" alt="Dashlet settings with section ordering, generic drive selection, appearance, startup, version and keyboard shortcut controls">

</details>

## What it does

- CPU usage with a bounded 60-second history, RAM used/total, and space per selected drive.
- Select an active Windows output device and control its master volume/mute.
- Per-app volume and mute controls for active audio sessions on the selected output.
- Play/pause and next for the active Windows media session. Click its title to select the existing source tab/window when Windows exposes it.
- Open the Recycle Bin or empty it after an explicit confirmation.
- Show, hide and reorder sections; select drives; customize tint and background opacity.
- Pin the panel to the desktop or use always-on-top mode, with dragging and an optional position lock.
- Save preferences and restore panel placement within the available monitor work area.
- Optional start at sign-in, single-instance behavior, a configurable global show/hide shortcut, and in-app GitHub update checking/install.

Monitoring and Windows controls run in the Rust backend. Hidden panels stop rendering updates and unnecessary native reads; enabled CPU history stays warm for reopening. See [performance and native validation](docs/validation/milestone-4.md) for measurements and their limits.

## Using Dashlet

Hover over the tray icon to open the popup, or click the icon to toggle it. The popup closes after the pointer leaves unless you move the pointer into the Dashlet window. You can also press **Ctrl+Alt+D**. Change or disable that shortcut in Settings. Use **Full/Minimal** to switch views, the monitor button to pin to the desktop, and the pin button for always-on-top mode. Drag a pinned panel by its header; enable **Lock position** to keep it in place.

The tray menu includes **Show Dashlet**, **Recover panel as popup** and **Quit**. Startup is off by default; enable it in Settings if wanted. A login launch starts hidden in the tray.

## Install and update

The current tested target is **Windows 11 x64** with Microsoft Edge WebView2. The per-user NSIS installer can bootstrap WebView2 if it is missing, which may require an internet connection. Windows 10 and ARM64 have not been validated; Linux is planned for later.

Download the [Dashlet v0.2.3 Windows x64 installer](https://github.com/AlexProkopiouMaas/dashlet/releases/tag/v0.2.3). See the [Windows installation guide](docs/release/windows.md) for install, update and uninstall instructions. The installer is not code-signed, so Windows SmartScreen may show a publisher warning.

Preferences live under `%APPDATA%\com.dashlet.app`, separately from the installed executable. The documented `/UPDATE` installer mode preserves preferences and startup registration. On full uninstall, leave the optional app-data removal checkbox unchecked to retain preferences.

## Development

Build requirements: Node.js 22.18+ (or a newer supported Node version), Rust's Windows MSVC toolchain, Visual Studio C++ Build Tools with the Windows SDK, and WebView2.

From the repository root:

```powershell
cd dashlet
npm ci
npm run tauri dev
```

Quit the installed copy before starting a development instance: they share an application identifier and single-instance behavior.

Run the checks and build the installer from `dashlet/`:

```powershell
npm test
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri build -- --bundles nsis
```

With the default Cargo target directory, the installer is written under `dashlet/src-tauri/target/release/bundle/nsis/`. The validation build uses an isolated `target-m5` directory instead; build outputs are ignored by Git.

## Roadmap

- Linux adapters and desktop integration after the Windows release.
- Possible later additions: network traffic, GPU/temperature monitoring and more themes.

See [PLAN.md](PLAN.md) for milestone scope and progress. Screenshot generation and privacy notes are in [docs/images](docs/images/README.md).

Created in [T3 Code](https://t3.codes).
