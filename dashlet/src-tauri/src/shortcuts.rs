use std::sync::{Mutex, OnceLock};
#[cfg(not(windows))]
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[derive(Default)]
struct Registration {
    raw: String,
    shortcut: Option<Shortcut>,
}
static REGISTERED: OnceLock<Mutex<Registration>> = OnceLock::new();
static STARTUP_ERROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn parse(value: &str) -> Result<Option<Shortcut>, String> {
    if value.trim().is_empty() {
        return Ok(None);
    }
    let shortcut = value
        .parse::<Shortcut>()
        .map_err(|_| "Invalid shortcut. Use a combination such as Ctrl+Alt+D".to_string())?;
    if !shortcut
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        return Err("Include Ctrl, Alt, or Super in the global shortcut".into());
    }
    Ok(Some(shortcut))
}

pub(super) fn configure(app: &tauri::AppHandle, value: &str) -> Result<String, String> {
    let desired = parse(value.trim())?;
    let mut current = REGISTERED
        .get_or_init(|| Mutex::new(Registration::default()))
        .lock()
        .map_err(|_| "Shortcut registration is unavailable")?;
    let previous = current.raw.clone();
    if desired != current.shortcut {
        // Register the replacement first: a conflict must leave the old key working.
        if let Some(shortcut) = desired {
            app.global_shortcut()
                .on_shortcut(shortcut, |app, _, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    #[cfg(windows)]
                    let window = super::panel_window(app);
                    #[cfg(not(windows))]
                    let window = app.get_webview_window("main");
                    if let Some(window) = window {
                        if window.is_visible().unwrap_or(false) {
                            let _ = window.hide();
                        } else {
                            super::show_panel(app);
                        }
                    } else {
                        super::show_panel(app);
                    }
                })
                .map_err(|error| {
                    eprintln!("Could not register global shortcut {value:?}: {error}");
                    "Shortcut unavailable. Choose another combination or apply again when it is free".to_string()
                })?;
        }
        if let Some(old) = current.shortcut {
            if let Err(error) = app.global_shortcut().unregister(old) {
                if let Some(new) = desired {
                    let _ = app.global_shortcut().unregister(new);
                }
                eprintln!("Could not remove previous global shortcut: {error}");
                return Err("Could not replace the previous shortcut. Please try again".into());
            }
        }
    }
    current.shortcut = desired;
    current.raw = value.trim().into();
    if let Ok(mut error) = STARTUP_ERROR.get_or_init(|| Mutex::new(None)).lock() {
        *error = None;
    }
    Ok(previous)
}

pub(super) fn initialize(app: &tauri::AppHandle, value: &str) {
    if let Err(error) = configure(app, value) {
        eprintln!("{error}");
        if let Ok(mut status) = STARTUP_ERROR.get_or_init(|| Mutex::new(None)).lock() {
            *status = Some(error);
        }
    }
}
pub(super) fn status() -> Option<String> {
    STARTUP_ERROR.get()?.lock().ok()?.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_shortcuts_without_stealing_plain_typing() {
        assert!(parse("Ctrl+Alt+D").unwrap().is_some());
        assert!(parse("").unwrap().is_none());
        assert!(parse("D").is_err());
        assert!(parse("Shift+D").is_err());
        assert!(parse("Ctrl+DefinitelyNotAKey").is_err());
    }
}
