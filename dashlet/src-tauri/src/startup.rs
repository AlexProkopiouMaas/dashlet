//! Sign-in registration is per-user even when Dashlet is elevated.
#[cfg(windows)]
mod platform {
    use auto_launch::{AutoLaunch, WindowsEnableMode};
    use std::path::Path;
    use windows_registry::CURRENT_USER;
    const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "Dashlet";

    fn optional<T>(result: windows_registry::Result<T>) -> Result<Option<T>, String> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                let not_found = windows_core::HRESULT::from_win32(windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND);
                if error.code().0 == not_found.0 { Ok(None) }
                else { Err(error.to_string()) }
            }
        }
    }
    fn quoted_path(path: &Path) -> Result<String, String> {
        let text = path.to_str().ok_or("Startup executable path is not valid Unicode")?;
        if !path.is_absolute() || text.contains(['"', '\0']) {
            return Err("Startup requires an absolute executable path".into());
        }
        let quoted = format!("\"{text}\"");
        if format!("{quoted} --autostart").encode_utf16().count() > 260 {
            return Err("Executable path is too long for Windows sign-in startup".into());
        }
        Ok(quoted)
    }
    fn launcher(path: &Path) -> Result<AutoLaunch, String> {
        Ok(AutoLaunch::new(NAME, &quoted_path(path)?, WindowsEnableMode::CurrentUser, &["--autostart"]))
    }
    fn owns(command: &str, path: &Path) -> Result<bool, String> {
        Ok(command.eq_ignore_ascii_case(&format!("{} --autostart", quoted_path(path)?)) ||
            command.eq_ignore_ascii_case(&format!("{} --autostart", path.display())))
    }
    fn owns_registration(key: &str, path: &Path) -> Result<bool, String> {
        match optional(CURRENT_USER.open(key).and_then(|key| key.get_string(NAME)))? {
            Some(command) => owns(&command, path),
            None => Ok(false),
        }
    }
    fn remove_owned(key: &str, path: &Path) -> Result<(), String> {
        if owns_registration(key, path)? {
            optional(CURRENT_USER.options().write().open(key).and_then(|key| key.remove_value(NAME)))?;
        }
        Ok(())
    }
    pub fn is_enabled() -> Result<bool, String> {
        let path = std::env::current_exe().map_err(|e| e.to_string())?;
        if !owns_registration(RUN_KEY, &path)? { return Ok(false); }
        // Preserve the library's read-only Task Manager override handling.
        launcher(&path)?.is_enabled().map_err(|e| e.to_string())
    }
    pub fn set_enabled(enabled: bool) -> Result<(), String> {
        let path = std::env::current_exe().map_err(|e| e.to_string())?;
        if enabled { launcher(&path)?.enable().map_err(|e| e.to_string()) }
        // The library's disable method tries both hives; restrict our removal.
        else { remove_owned(RUN_KEY, &path) }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn quoted_startup_paths_and_legacy_ownership() {
            let path = Path::new(r"C:\Users\A User\Åpps\dashlet.exe");
            assert_eq!(quoted_path(path).unwrap(), r#""C:\Users\A User\Åpps\dashlet.exe""#);
            assert!(owns(&format!("{} --autostart", path.display()), path).unwrap());
            assert!(owns(&format!("{} --autostart", quoted_path(path).unwrap()), path).unwrap());
            assert!(!owns(r"C:\Other\dashlet.exe --autostart", path).unwrap());
            assert!(!owns(&format!("{} --autostart --other", quoted_path(path).unwrap()), path).unwrap());
        }
        #[test]
        fn rejects_unusable_startup_commands() {
            assert!(quoted_path(Path::new("relative.exe")).is_err());
            assert!(quoted_path(Path::new("C:\\bad\"path.exe")).is_err());
            assert!(quoted_path(Path::new(&format!("C:\\{}.exe", "a".repeat(260)))).is_err());
        }
        #[test]
        fn removal_is_scoped_owned_and_idempotent() {
            let timestamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            struct Fixture(String);
            impl Drop for Fixture {
                fn drop(&mut self) {
                    assert!(self.0.starts_with(r"SOFTWARE\Dashlet\Tests\Startup-"));
                    let _ = CURRENT_USER.remove_tree(&self.0);
                }
            }
            let fixture = Fixture(format!(r"SOFTWARE\Dashlet\Tests\Startup-{}-{timestamp}", std::process::id()));
            let path = Path::new(r"C:\Apps\dashlet.exe");
            remove_owned(&fixture.0, path).unwrap();
            let key = CURRENT_USER.create(&fixture.0).unwrap();
            key.set_string(NAME, r"C:\Other\dashlet.exe --autostart").unwrap();
            key.set_string("Other application", "unchanged").unwrap();
            remove_owned(&fixture.0, path).unwrap();
            assert_eq!(key.get_string(NAME).unwrap(), r"C:\Other\dashlet.exe --autostart");
            key.set_string(NAME, r#""C:\Apps\dashlet.exe" --autostart"#).unwrap();
            assert!(owns_registration(&fixture.0, path).unwrap());
            remove_owned(&fixture.0, path).unwrap();
            remove_owned(&fixture.0, path).unwrap();
            assert!(optional(key.get_string(NAME)).unwrap().is_none());
            assert_eq!(key.get_string("Other application").unwrap(), "unchanged");
        }
    }
}
#[cfg(windows)]
pub use platform::{is_enabled, set_enabled};
#[cfg(not(windows))]
pub fn is_enabled() -> Result<bool, String> { Err("Sign-in startup is currently supported on Windows only".into()) }
#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool) -> Result<(), String> { Err("Sign-in startup is currently supported on Windows only".into()) }
