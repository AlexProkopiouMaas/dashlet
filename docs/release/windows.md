# Dashlet for Windows

## Supported environment

The current release target is 64-bit Windows 11. Native checks have been performed on Windows 11 Home, build 26300; this does not establish a minimum supported Windows 11 build. Windows 10 and ARM64 are not yet declared supported. Dashlet requires the Microsoft Edge WebView2 Runtime. The NSIS installer silently downloads and installs the WebView2 bootstrapper when the runtime is missing, so an internet connection may be required during installation.

## Install and update

Download [`Dashlet_0.2.2_x64-setup.exe` from the v0.2.2 release](https://github.com/AlexProkopiouMaas/dashlet/releases/tag/v0.2.2) and run it. The repository and release are private, so GitHub access is required. The installer is per-user and does not require administrator privileges. Follow the Start Menu shortcut or use the system tray icon to show Dashlet.

Dashlet can check the GitHub latest release from Settings. When a newer x64 installer is available, **Download and install** downloads the repository release asset, starts it with `/UPDATE`, and closes Dashlet so NSIS can replace the installed files. This update mode preserves startup registration as well as preferences. The current installer is unsigned, so Windows may show its normal SmartScreen warning; no cryptographic signature verification is performed by the in-app updater. If the check or download is unavailable, close Dashlet, download the newer installer manually, and run it with `/UPDATE`, then launch the updated app. Keep the existing application identifier (`com.dashlet.app`) across upgrades; preferences are stored separately under `%APPDATA%\com.dashlet.app` and are not part of the install directory.

Release installers are not code-signed yet, so Windows SmartScreen may show a publisher warning. The updater intentionally remains disabled when no matching x64 release asset is available.

## Start at sign-in

Start-at-sign-in is optional and off by default. Change **Settings → Startup → Start Dashlet when I sign in** to register or remove the current user's startup entry. When launched by that entry, Dashlet starts in the tray without opening the panel. Opening another Dashlet instance focuses the existing instance.

Uninstall removes the startup entry when it points to that installation. The update path preserves it. A registration pointing to another installation or developer build is left alone.

## Uninstall and settings

Uninstall Dashlet from **Windows Settings → Apps → Installed apps**. Leave the optional application-data removal checkbox unchecked to preserve preferences in `%APPDATA%\com.dashlet.app` for a later reinstall. Selecting that checkbox removes preferences as well. Updates preserve the separate preferences directory.

## Release validation limitations

The installer builds as a 64-bit NSIS setup executable. Install, upgrade, uninstall and direct hidden-startup checks passed on the existing development PC, and the user confirmed startup after actual sign-in for that installed candidate. A clean Windows 11 Home build 26300.9457 guest passed the complete runtime-present install/UI/startup/single-instance/uninstall lifecycle with the latest startup correction. The WebView2-missing bootstrapper path also passed in a snapshot-protected clone of an existing Windows 10 installation; this is not a clean Windows 10 installation or a Windows 10 support claim. Hosted Windows Server validation is supplementary evidence. See the [validation report](../validation/milestone-5.md) and retained [evidence](../validation/milestone-5-evidence/).
