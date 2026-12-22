use serde::{Deserialize, Serialize};
mod sampler;
mod shortcuts;
mod integration_events;
mod startup;
mod audio;
mod updates;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, WebviewWindow,
};
use std::sync::{Mutex, OnceLock};
use audio::{AudioStatus, MixerSession, OutputDevice};
#[cfg(windows)]
use std::time::Instant;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[cfg(windows)]
static LAST_TRAY_RECT: OnceLock<Mutex<Option<tauri::Rect>>> = OnceLock::new();
#[cfg(windows)]
static LAST_TRAY_TOGGLE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
#[cfg(windows)]
static TRAY_HOVER_GENERATION: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct UserSettings {
    version: u32,
    sections: Vec<String>,
    hidden: Vec<String>,
    drives: Vec<String>,
    all_drives: bool,
    tint: String,
    opacity: u8,
    mode: String,
    locked: bool,
    position: Option<(i32, i32)>,
    shortcut: String,
    output_device: Option<String>,
    show_on_hover: bool,
}
impl Default for UserSettings {
    fn default() -> Self { Self { version: 3, sections: vec!["cpu".into(),"memory".into(),"drives".into(),"controls".into()], hidden: vec![], drives: vec![], all_drives: true, tint: "#2491ef".into(), opacity: 95, mode: "popup".into(), locked: false, position: None, shortcut: "Ctrl+Alt+D".into(), output_device: None, show_on_hover: true } }
}
fn settings_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("settings.json"))
}
fn normalize_settings(mut settings: UserSettings) -> UserSettings {
    if settings.version == 1 {
        settings.all_drives = settings.drives.is_empty();
        settings.version = 3;
    } else if settings.version == 2 { settings.version = 3; }
    else if settings.version != 3 { settings = UserSettings::default(); }
    let valid_sections = UserSettings::default().sections;
    settings.sections.retain(|s| valid_sections.contains(s));
    for section in valid_sections { if !settings.sections.contains(&section) { settings.sections.push(section); } }
    settings.hidden.retain(|section| settings.sections.contains(section));
    if !settings.tint.starts_with('#') || settings.tint.len()!=7 || !settings.tint[1..].bytes().all(|b|b.is_ascii_hexdigit()) { settings.tint="#2491ef".into(); }
    settings.opacity=settings.opacity.clamp(35,100);
    if !["popup","desktop","top"].contains(&settings.mode.as_str()) { settings.mode="popup".into(); }
    settings
}
fn persist_settings(path: &std::path::Path, settings: &UserSettings) -> Result<(), String> {
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(temp, path).map_err(|e| e.to_string())
}
#[tauri::command]
fn load_settings(app: tauri::AppHandle) -> Result<UserSettings, String> {
    let path = settings_path(&app)?;
    let settings = match std::fs::read(&path) { Ok(bytes) => serde_json::from_slice::<UserSettings>(&bytes).unwrap_or_default(), Err(e) if e.kind() == std::io::ErrorKind::NotFound => UserSettings::default(), Err(e) => return Err(e.to_string()) };
    Ok(normalize_settings(settings))
}
#[tauri::command]
fn save_settings(app: tauri::AppHandle, mut settings: UserSettings, retry_shortcut:Option<bool>) -> Result<(), String> {
    settings.version = 3;
    if !settings.tint.starts_with('#') || settings.tint.len() != 7 || !settings.tint[1..].bytes().all(|b| b.is_ascii_hexdigit()) { return Err("Tint must be a six-digit hex color".into()); }
    settings.opacity = settings.opacity.clamp(35, 100);
    settings.shortcut=settings.shortcut.trim().into();
    let path = settings_path(&app)?;
    let previous=load_settings(app.clone())?;
    let old_registration=if previous.shortcut!=settings.shortcut || retry_shortcut.unwrap_or(false){Some(shortcuts::configure(&app,&settings.shortcut)?)}else{None};
    if let Err(error)=persist_settings(&path,&settings){
        if let Some(old)=old_registration{let _=shortcuts::configure(&app,&old);}
        return Err(error);
    }
    sampler::configure(&settings);
    Ok(())
}

#[tauri::command]
fn shortcut_status()->Option<String>{shortcuts::status()}

#[tauri::command]
fn start_at_login_status() -> Result<bool, String> { startup::is_enabled() }
#[tauri::command]
fn set_start_at_login(enabled: bool) -> Result<(), String> { startup::set_enabled(enabled) }
fn clamp_window_position(x:i32,y:i32, monitor:tauri::PhysicalPosition<i32>, monitor_size:tauri::PhysicalSize<u32>, panel_size:tauri::PhysicalSize<u32>) -> (i32,i32) {
    let left=monitor.x; let top=monitor.y;
    let max_x=(left+monitor_size.width as i32-panel_size.width.min(monitor_size.width) as i32).max(left);
    let max_y=(top+monitor_size.height as i32-panel_size.height.min(monitor_size.height) as i32).max(top);
    (x.clamp(left,max_x),y.clamp(top,max_y))
}
fn point_in_monitor_bounds(x:i32,y:i32,position:tauri::PhysicalPosition<i32>,size:tauri::PhysicalSize<u32>) -> bool {
    x >= position.x
        && y >= position.y
        && x < position.x.saturating_add(size.width as i32)
        && y < position.y.saturating_add(size.height as i32)
}
fn logical_size_inside_work_area(
    current_size: tauri::PhysicalSize<u32>,
    work_area_size: tauri::PhysicalSize<u32>,
    scale_factor: f64,
) -> (f64, f64) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 { scale_factor } else { 1.0 };
    (
        current_size.width.min(work_area_size.width) as f64 / scale,
        current_size.height.min(work_area_size.height) as f64 / scale,
    )
}
fn monitor_for_position(window: &WebviewWindow, x: i32, y: i32) -> Result<tauri::Monitor, String> {
    let monitors = window.available_monitors().map_err(|e| e.to_string())?;
    monitors.iter().min_by_key(|monitor| distance_to_monitor_bounds(x, y, *monitor.position(), *monitor.size())).cloned()
        .ok_or_else(|| "No available monitor".to_string())
}

fn distance_to_monitor_bounds(x:i32,y:i32,position:tauri::PhysicalPosition<i32>,size:tauri::PhysicalSize<u32>) -> u128 {
    let left=position.x as i64;
    let top=position.y as i64;
    let right=left+size.width.saturating_sub(1) as i64;
    let bottom=top+size.height.saturating_sub(1) as i64;
    let dx=(x as i64-(x as i64).clamp(left,right)) as i128;
    let dy=(y as i64-(y as i64).clamp(top,bottom)) as i128;
    (dx*dx+dy*dy) as u128
}
fn set_panel_position_inner(window: &WebviewWindow, x: i32, y: i32) -> Result<(i32, i32), String> {
    let target = monitor_for_position(window, x, y)?;
    let size = window.outer_size().map_err(|e| e.to_string())?;
    let work_area=target.work_area();
    let (x,y)=clamp_window_position(x,y,work_area.position,work_area.size,size);
    let current = window.outer_position().map_err(|e| e.to_string())?;
    if current.x != x || current.y != y {
        #[cfg(windows)] set_window_screen_position(window, x, y)?;
        #[cfg(not(windows))] window.set_position(tauri::PhysicalPosition::new(x,y)).map_err(|e| e.to_string())?;
    }
    Ok((x,y))
}

#[tauri::command]
async fn set_panel_position(window: WebviewWindow, x: i32, y: i32) -> Result<(i32, i32), String> {
    set_panel_position_inner(&window, x, y)
}

#[cfg(windows)]
fn keep_pinned_panel_in_work_area(window: &WebviewWindow) -> Result<(i32, i32), String> {
    let position = window.outer_position().map_err(|e| e.to_string())?;
    let monitor = monitor_for_position(window, position.x, position.y)?;
    let work_area = monitor.work_area();
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let current_size = window.outer_size().map_err(|e| e.to_string())?;
    if current_size.width > work_area.size.width || current_size.height > work_area.size.height {
        let (width,height) = logical_size_inside_work_area(current_size, work_area.size, scale);
        window.set_size(tauri::LogicalSize::new(width.max(1.0),height.max(1.0))).map_err(|e| e.to_string())?;
    }
    set_panel_position_inner(window, position.x, position.y)
}

#[cfg(windows)]
fn set_window_screen_position(window: &WebviewWindow, x: i32, y: i32) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::ScreenToClient,
        UI::WindowsAndMessaging::{GetParent, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER},
    };

    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    let parent = unsafe { GetParent(hwnd.0) };
    if !parent.is_null() && parent == desktop_worker()? {
        let mut point = POINT { x, y };
        if unsafe { ScreenToClient(parent, &mut point) } == 0 {
            return Err("Could not convert the panel position to desktop coordinates".into());
        }
        if unsafe { SetWindowPos(hwnd.0, std::ptr::null_mut(), point.x, point.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) } == 0 {
            return Err("Windows could not move Dashlet on the desktop".into());
        }
        Ok(())
    } else {
        window.set_position(tauri::PhysicalPosition::new(x,y)).map_err(|e| e.to_string())
    }
}

#[tauri::command]
async fn get_panel_position(window: WebviewWindow) -> Result<(i32, i32), String> {
    let position = window.outer_position().map_err(|e| e.to_string())?;
    Ok((position.x, position.y))
}
#[tauri::command]
async fn position_has_connected_monitor(window: WebviewWindow, x: i32, y: i32) -> Result<bool, String> {
    let monitors = window.available_monitors().map_err(|e| e.to_string())?;
    Ok(monitors.iter().any(|monitor| point_in_monitor_bounds(x, y, *monitor.position(), *monitor.size())))
}
#[cfg(windows)]
static DESKTOP_PINNED: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static PANEL_PINNED: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static START_HIDDEN: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static SUPPRESS_POPUP_DISMISS: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static PANEL_DIALOG_OPEN: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static RECOVERED_WINDOW_ID: AtomicUsize = AtomicUsize::new(1);
#[cfg(windows)]
static PENDING_PANEL_STARTUP: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();

fn panel_app_url() -> tauri::WebviewUrl {
    // Tauri maps exact index.html to the app root. Appending a query here
    // instead navigates SvelteKit to /index.html, which is not a page route.
    tauri::WebviewUrl::App("index.html".into())
}

#[cfg(windows)]
fn pending_panel_startup(label: &str) -> Option<Instant> {
    PENDING_PANEL_STARTUP.get()?.lock().ok()?.as_ref()
        .filter(|(pending, _)| pending == label).map(|(_, started)| *started)
}

#[cfg(windows)]
fn clear_pending_panel_startup(label: &str) -> bool {
    let Some(pending) = PENDING_PANEL_STARTUP.get() else { return false; };
    let Ok(mut pending) = pending.lock() else { return false; };
    if pending.as_ref().is_some_and(|(current, _)| current == label) {
        *pending = None;
        true
    } else { false }
}

fn present_panel(window: &WebviewWindow, focus: bool) -> Result<(), String> {
    #[cfg(windows)]
    if START_HIDDEN.load(Ordering::Acquire) || pending_panel_startup(window.label()).is_some() { return Ok(()); }
    window.show().map_err(|error| error.to_string())?;
    if focus { window.set_focus().map_err(|error| error.to_string())?; }
    Ok(())
}

#[tauri::command]
fn complete_panel_startup(window: WebviewWindow) -> Result<(), String> {
    #[cfg(windows)]
    if clear_pending_panel_startup(window.label()) {
        // The dashboard has loaded settings, fitted its contents, and restored
        // its final screen position. Do not expose temporary recovery bounds.
        present_panel(&window, false)?;
    }
    Ok(())
}

#[cfg(windows)]
fn popup_should_dismiss(pinned: bool, dialog_open: bool, suppression_active: bool) -> bool {
    !pinned && !dialog_open && !suppression_active
}

#[derive(Clone, PartialEq, Serialize)]
struct Drive { name: String, total: u64, available: u64 }

#[derive(Clone, PartialEq, Serialize)]
struct Probe {
    cpu_percent: f32,
    cpu_history: Vec<f32>,
    memory_used: u64,
    memory_total: u64,
    drives: Vec<Drive>,
    media: MediaStatus,
    audio: AudioStatus,
    recycle_bin: BinStatus,
}

#[derive(Clone, PartialEq, Serialize)]
struct MediaStatus { available: bool, title: String, artist: String, source: String, message: String }

#[cfg(windows)]
fn current_media() -> MediaStatus {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
    let result = pollster::block_on(async {
        let manager = Manager::RequestAsync()?.await?;
        if manager.GetSessions()?.Size()? == 0 {
            return Ok::<_, windows::core::Error>(None);
        }
        let session = manager.GetCurrentSession()?;
        let props = session.TryGetMediaPropertiesAsync()?.await?;
        Ok(Some((props.Title()?.to_string(), props.Artist()?.to_string(), session.SourceAppUserModelId()?.to_string())))
    });
    match result {
        Ok(Some((title, artist, source))) => MediaStatus { available:true, title, artist, source, message:"Active Windows media session".into() },
        Ok(None) => MediaStatus { available:false, title:String::new(), artist:String::new(), source:String::new(), message:"No active media session".into() },
        Err(error) => MediaStatus { available:false, title:String::new(), artist:String::new(), source:String::new(), message:format!("Media status unavailable: {error}") },
    }
}
#[cfg(not(windows))]
fn current_media() -> MediaStatus { MediaStatus { available:false,title:String::new(),artist:String::new(),source:String::new(),message:"Not supported".into() } }

fn media_source_target(source: &str) -> Result<Vec<u16>, String> {
    let source = source.trim();
    if source.is_empty() {
        return Err("The active media session did not provide an application ID".into());
    }
    if source.chars().any(|character| character == '\0' || character == '\\' || character == '/') {
        return Err("The media application ID is not a valid Windows application ID".into());
    }
    let target = if source.to_ascii_lowercase().ends_with(".exe") {
        let mut system = sysinfo::System::new();
        system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        system
            .processes()
            .values()
            .find(|process| process.name().to_string_lossy().eq_ignore_ascii_case(source))
            .and_then(|process| process.exe())
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|| source.to_owned())
    } else {
        format!("shell:AppsFolder\\{source}")
    };
    Ok(format!("{target}\0").encode_utf16().collect())
}

#[cfg(windows)]
fn select_media_tab(hwnd: windows::Win32::Foundation::HWND, media_title: &str) -> Result<bool, String> {
    use windows::Win32::{
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::Accessibility::{
            IUIAutomation, IUIAutomationSelectionItemPattern, CUIAutomation,
            TreeScope_Descendants, UIA_SelectionItemPatternId,
        },
    };
    if media_title.trim().is_empty() {
        return Ok(false);
    }
    let automation: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
        .map_err(|error| error.to_string())?;
    let root = unsafe { automation.ElementFromHandle(hwnd) }.map_err(|error| error.to_string())?;
    let condition = unsafe { automation.CreateTrueCondition() }.map_err(|error| error.to_string())?;
    let elements = unsafe { root.FindAll(TreeScope_Descendants, &condition) }.map_err(|error| error.to_string())?;
    let count = unsafe { elements.Length() }.map_err(|error| error.to_string())?;
    for index in 0..count {
        let element = unsafe { elements.GetElement(index) }.map_err(|error| error.to_string())?;
        let Ok(name) = (unsafe { element.CurrentName() }) else { continue; };
        let name = name.to_string();
        if !name.contains(media_title) {
            continue;
        }
        if let Ok(pattern) = unsafe { element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) } {
            unsafe { pattern.Select() }.map_err(|error| error.to_string())?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(windows)]
fn focus_existing_media_window(source: &str, media_title: Option<&str>) -> Result<bool, String> {
    use windows::Win32::{
        Foundation::{HWND, LPARAM},
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED},
        UI::{
            Shell::PropertiesSystem::{IPropertyStore, PSFormatForDisplayAlloc, SHGetPropertyStoreForWindow},
            WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, SW_RESTORE, WNDENUMPROC},
        },
    };

    struct Search {
        source: String,
        title: Option<String>,
        hwnd: Option<HWND>,
    }

    unsafe extern "system" fn find_window(hwnd: HWND, parameter: LPARAM) -> windows::core::BOOL {
        unsafe {
            let search = &mut *(parameter.0 as *mut Search);
            if !IsWindowVisible(hwnd).as_bool() {
                return windows::core::BOOL(1);
            }
            if let Some(title) = search.title.as_deref().filter(|title| !title.trim().is_empty()) {
                let length = GetWindowTextLengthW(hwnd);
                if length > 0 {
                    let mut buffer = vec![0u16; length as usize + 1];
                    let written = GetWindowTextW(hwnd, &mut buffer);
                    let current = String::from_utf16_lossy(&buffer[..written.max(0) as usize]);
                    if current.contains(title) || title.contains(&current) {
                        search.hwnd = Some(hwnd);
                        return windows::core::BOOL(0);
                    }
                }
            }
            let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) else {
                return windows::core::BOOL(1);
            };
            let Ok(value) = store.GetValue(&PKEY_AppUserModel_ID) else {
                return windows::core::BOOL(1);
            };
            let Ok(text) = PSFormatForDisplayAlloc(&PKEY_AppUserModel_ID, &value, Default::default()) else {
                return windows::core::BOOL(1);
            };
            let current = text.to_string().unwrap_or_default();
            CoTaskMemFree(Some(text.0 as _));
            if current.eq_ignore_ascii_case(&search.source) {
                search.hwnd = Some(hwnd);
                return windows::core::BOOL(0);
            }
            windows::core::BOOL(1)
        }
    }

    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let already_initialized = init.0 == 0x80010106u32 as i32;
    if init.is_err() && !already_initialized {
        return Err(windows::core::Error::from_hresult(init).to_string());
    }
    let mut search = Search { source: source.to_owned(), title: media_title.map(str::to_owned), hwnd: None };
    let callback: WNDENUMPROC = Some(find_window);
    let result = unsafe { EnumWindows(callback, LPARAM(&mut search as *mut _ as isize)) };
    if !already_initialized {
        unsafe { CoUninitialize(); }
    }
    if let Err(error) = result {
        // EnumWindows reports a normal early stop as FALSE with last-error 0
        // when the callback found the matching media window.
        if error.code().0 != 0 {
            return Err(error.to_string());
        }
    }
    if let Some(hwnd) = search.hwnd {
        if let Some(title) = media_title {
            let _ = select_media_tab(hwnd, title);
        }
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if !SetForegroundWindow(hwnd).as_bool() {
                return Err("Windows did not allow the media application window to receive focus".into());
            }
        }
        return Ok(true);
    }
    Ok(false)
}

#[tauri::command]
fn open_media_source(source: String, title: Option<String>) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        if focus_existing_media_window(source.trim(), title.as_deref())? {
            return Ok(());
        }
        let target = media_source_target(&source)?;
        let operation: Vec<u16> = "open\0".encode_utf16().collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            return Err(format!("Windows could not open the media application ({})", result as isize));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = source;
        Err("Opening the media application is supported on Windows only".into())
    }
}

#[tauri::command]
async fn control_media(action: String) -> Result<(), String> {
    if !["toggle","next"].contains(&action.as_str()){return Err("Unknown media action".into());}
    tauri::async_runtime::spawn_blocking(move||control_media_inner(action)).await.map_err(|error|error.to_string())?
}

fn control_media_inner(action:String)->Result<(),String>{
    #[cfg(windows)] {
        use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
        let accepted = pollster::block_on(async {
            let manager = Manager::RequestAsync()?.await?;
            let session = manager.GetCurrentSession()?;
            let accepted = match action.as_str() {
                "toggle" => session.TryTogglePlayPauseAsync()?.await?,
                "next" => session.TrySkipNextAsync()?.await?,
                _ => return Err(windows::core::Error::from_hresult(windows::core::HRESULT(0x80070057u32 as i32))),
            };
            Ok::<bool,windows::core::Error>(accepted)
        }).map_err(|e| e.to_string())?;
        if !accepted { return Err("The active media session does not support that control".into()); }
        Ok(())
    }
    #[cfg(not(windows))] { let _=action; Err("Not supported".into()) }
}

#[tauri::command]
fn audio_devices() -> Result<Vec<OutputDevice>, String> {
    audio::devices().map_err(|error| error.to_string())
}

#[tauri::command]
fn audio_sessions(device_id: Option<String>) -> Result<Vec<MixerSession>, String> {
    audio::sessions(device_id.as_deref()).map_err(|error| error.to_string())
}

#[tauri::command]
async fn set_master_volume(volume: f32, device_id: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || audio::set_volume(device_id.as_deref(), volume).map_err(|error| error.to_string()))
        .await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn set_master_mute(muted: bool, device_id: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || audio::set_mute(device_id.as_deref(), muted).map_err(|error| error.to_string()))
        .await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn set_mixer_volume(device_id: Option<String>, session_id: String, volume: f32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || audio::set_session_volume(device_id.as_deref(), &session_id, volume).map_err(|error| error.to_string()))
        .await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn set_mixer_mute(device_id: Option<String>, session_id: String, muted: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || audio::set_session_mute(device_id.as_deref(), &session_id, muted).map_err(|error| error.to_string()))
        .await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn check_for_updates() -> Result<updates::UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(updates::check).await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<updates::UpdateInfo, String> {
    let result = tauri::async_runtime::spawn_blocking(updates::install).await.map_err(|error| error.to_string())??;
    app.exit(0);
    Ok(result)
}

#[tauri::command]
fn media_key(action: String) -> Result<(), String> {
    #[cfg(windows)] {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE};
        let key = match action.as_str() { "toggle" => VK_MEDIA_PLAY_PAUSE, "next" => VK_MEDIA_NEXT_TRACK, _ => return Err("Unknown media action".into()) };
        unsafe { keybd_event(key as u8, 0, 0, 0); keybd_event(key as u8, 0, KEYEVENTF_KEYUP, 0); }
        Ok(())
    }
    #[cfg(not(windows))] { let _=action; Err("Media controls are not supported on this platform".into()) }
}

#[derive(Clone, PartialEq, Serialize)]
struct BinStatus { available: bool, items: u32, bytes: u64, message: String }

#[cfg(windows)]
fn bin_status() -> BinStatus {
    use std::mem::MaybeUninit;
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    let mut info = MaybeUninit::<SHQUERYRBINFO>::zeroed();
    unsafe {
        let ptr = info.as_mut_ptr();
        (*ptr).cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
        let hr = SHQueryRecycleBinW(std::ptr::null(), ptr);
        if hr >= 0 {
            let info = info.assume_init();
            BinStatus { available: true, items: info.i64NumItems.min(u32::MAX as i64) as u32, bytes: info.i64Size.max(0) as u64,
                message: format!("{} items · {:.1} MB", info.i64NumItems, info.i64Size as f64 / 1_048_576.0) }
        } else { BinStatus { available: false, items: 0, bytes: 0, message: format!("Shell query failed (HRESULT {hr:#x})") } }
    }
}

#[cfg(not(windows))]
fn bin_status() -> BinStatus { BinStatus { available:false, items:0, bytes:0, message:"Not supported on this platform".into() } }

#[tauri::command]
fn system_probe(window:WebviewWindow,force:Option<bool>) -> Option<Probe> {
    // A replacement document needs cached data to fit itself before appearing.
    // Hidden callers never trigger native reads; normal hidden views have no timer.
    if window.is_visible().unwrap_or(false) && force.unwrap_or(false) {sampler::request_controls();}
    sampler::snapshot()
}

#[tauri::command]
fn set_monitor_settings_open(open:bool){sampler::settings_open(open);}

#[tauri::command]
fn open_recycle_bin() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let operation: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = "::{645FF040-5081-101B-9F08-00AA002F954E}\0".encode_utf16().collect();
        let result = unsafe { ShellExecuteW(std::ptr::null_mut(), operation.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
        if result as isize <= 32 { return Err(format!("ShellExecute failed ({})", result as isize)); }
        Ok(())
    }
    #[cfg(not(windows))]
    { Err("Recycle bin open is not supported on this platform".into()) }
}

#[tauri::command]
fn empty_recycle_bin() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND};
        let hr = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) };
        if hr < 0 { return Err(format!("Empty recycle bin failed (HRESULT {hr:#x})")); }
        Ok(())
    }
    #[cfg(not(windows))]
    { Err("Recycle bin empty is not supported on this platform".into()) }
}

#[tauri::command]
fn set_popup_dialog(open: bool) {
    #[cfg(windows)] PANEL_DIALOG_OPEN.store(open, Ordering::Release);
    #[cfg(not(windows))] let _ = open;
}

#[tauri::command]
fn hide_popup(window: WebviewWindow) {
    #[cfg(windows)]
    if PANEL_PINNED.load(Ordering::Acquire) || PANEL_DIALOG_OPEN.load(Ordering::Acquire) { return; }
    let _ = window.hide();
}

#[tauri::command]
async fn set_pin_mode(window: WebviewWindow, mode: String) -> Result<(), String> {
    match mode.as_str() {
        "desktop" => {
            #[cfg(windows)] {
                // Mark it pinned before any operation that can change focus; a
                // queued Focused(false) event must not hide the new desktop panel.
                PANEL_PINNED.store(true, Ordering::Release);
                DESKTOP_PINNED.store(true, Ordering::Release);
            }
            if let Err(error) = window.set_always_on_top(false) {
                #[cfg(windows)] {
                    PANEL_PINNED.store(false, Ordering::Release);
                    DESKTOP_PINNED.store(false, Ordering::Release);
                }
                return Err(error.to_string());
            }
            #[cfg(windows)] {
                if let Err(error) = attach_to_desktop(&window) {
                    PANEL_PINNED.store(false, Ordering::Release);
                    DESKTOP_PINNED.store(false, Ordering::Release);
                    return Err(error);
                }
            }
            present_panel(&window, false)
        },
        "top" => {
            #[cfg(windows)] {
                DESKTOP_PINNED.store(false, Ordering::Release);
                PANEL_PINNED.store(true, Ordering::Release);
                if let Err(error) = detach_from_desktop(&window) {
                    DESKTOP_PINNED.store(true, Ordering::Release);
                    return Err(error);
                }
            }
            window.set_always_on_top(true).map_err(|e| e.to_string())?;
            present_panel(&window, false)
        },
        "popup" => {
            #[cfg(windows)] {
                DESKTOP_PINNED.store(false, Ordering::Release);
                detach_from_desktop(&window)?;
                PANEL_PINNED.store(false, Ordering::Release);
            }
            window.set_always_on_top(false).map_err(|e| e.to_string())?;
            present_panel(&window, true)
        },
        _ => return Err("Unknown pin mode".into()),
    }.map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_panel_size(window: WebviewWindow, minimal: bool, scale_factor: f64) -> Result<(), String> {
    #[cfg(windows)] suppress_popup_dismissal();
    let (width, height): (f64, f64) = if minimal { (370.0, 540.0) } else { (520.0, 650.0) };
    let position = window.outer_position().map_err(|e| e.to_string())?;
    let monitor = monitor_for_position(&window, position.x, position.y)?;
    let (size, content_scale) = panel_content_fit(width, height, scale_factor, monitor.work_area().size)?;
    window.set_size(size).map_err(|e| e.to_string())?;
    #[cfg(windows)] apply_panel_corner_region(&window, size, 18.0*scale_factor*content_scale)?;
    #[cfg(windows)] {
        if !PANEL_PINNED.load(Ordering::Acquire) {
            place_popup(&window, last_tray_rect())?;
        } else {
            let position=window.outer_position().map_err(|e|e.to_string())?;
            set_panel_position(window.clone(),position.x,position.y).await?;
        }
    }
    Ok(())
}

#[tauri::command]
async fn fit_panel_height(window: WebviewWindow, height: f64, minimal: bool, scale_factor: f64) -> Result<f64, String> {
    let position = window.outer_position().map_err(|e| e.to_string())?;
    let monitor = monitor_for_position(&window, position.x, position.y)?;
    let width = if minimal { 370.0 } else { 520.0 };
    let (size, content_scale) = panel_content_fit(width, height, scale_factor, monitor.work_area().size)?;
    let inner = window.inner_size().map_err(|e| e.to_string())?;
    if inner != size {
        window.set_size(size).map_err(|e| e.to_string())?;
        #[cfg(windows)] {
            if !PANEL_PINNED.load(Ordering::Acquire) {
                place_popup(&window, last_tray_rect())?;
            } else {
                let position=window.outer_position().map_err(|e|e.to_string())?;
                set_panel_position(window.clone(),position.x,position.y).await?;
            }
        }
    }
    #[cfg(windows)] apply_panel_corner_region(&window, size, 18.0*scale_factor*content_scale)?;
    Ok(content_scale)
}

#[cfg(windows)]
fn apply_panel_corner_region(window:&WebviewWindow,size:tauri::PhysicalSize<u32>,radius:f64) -> Result<(),String> {
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn,CreateRoundRectRgn,DeleteObject,EqualRgn,GetWindowRgn,SetWindowRgn};
    let hwnd=window.hwnd().map_err(|e|e.to_string())?.0 as isize;
    let diameter=(radius*2.0).round().max(1.0).min(size.width.min(size.height) as f64) as i32;
    window.run_on_main_thread(move || unsafe {
        // Explorer-parented WebViews can expose an opaque rectangular native
        // surface through transparent CSS corners. Clip that surface too.
        let region=CreateRoundRectRgn(0,0,size.width as i32+1,size.height as i32+1,diameter,diameter);
        if region.is_null() { eprintln!("Could not create Dashlet's rounded window region");return; }
        let previous=CreateRectRgn(0,0,0,0);
        let unchanged=!previous.is_null() && GetWindowRgn(hwnd as _,previous)!=0 && EqualRgn(previous,region)!=0;
        if !previous.is_null() { DeleteObject(previous); }
        if unchanged { DeleteObject(region);return; }
        // On success Windows owns the region. Avoid reapplying an unchanged
        // region, which would produce unnecessary native resize notifications.
        if SetWindowRgn(hwnd as _,region,1)==0 {
            DeleteObject(region);
            eprintln!("Could not apply Dashlet's rounded window region");
        }
    }).map_err(|e|e.to_string())
}

fn panel_content_fit(width:f64,height:f64,webview_scale:f64,work_area:tauri::PhysicalSize<u32>) -> Result<(tauri::PhysicalSize<u32>,f64),String> {
    if !width.is_finite() || !height.is_finite() || width<=0.0 || height<=0.0 || height>1_000_000.0 {
        return Err("Panel content dimensions must be positive and finite".into());
    }
    if !webview_scale.is_finite() || !(0.25..=8.0).contains(&webview_scale) || work_area.width==0 || work_area.height==0 {
        return Err("Panel display scale or work area is invalid".into());
    }
    // Explorer parenting can leave Tao's cached DPI different from WebView2's
    // rendering DPI. Convert browser CSS pixels explicitly to native pixels.
    let content_scale=1.0_f64.min(work_area.width as f64/webview_scale/width).min(work_area.height as f64/webview_scale/height);
    let size=tauri::PhysicalSize::new(
        ((width*content_scale*webview_scale).ceil() as u32).clamp(1,work_area.width),
        ((height*content_scale*webview_scale).ceil() as u32).clamp(1,work_area.height),
    );
    Ok((size,content_scale))
}

#[cfg(windows)]
fn desktop_worker() -> Result<windows_sys::Win32::Foundation::HWND, String> {
    use windows_sys::Win32::{Foundation::{HWND, LPARAM}, UI::{Input::KeyboardAndMouse::IsWindowEnabled,WindowsAndMessaging::{EnumWindows,FindWindowExW,FindWindowW}}};
    unsafe extern "system" fn find_worker(hwnd: HWND, data: LPARAM) -> i32 {
        use windows_sys::Win32::UI::{Input::KeyboardAndMouse::IsWindowEnabled,WindowsAndMessaging::FindWindowExW};
        let view = unsafe { FindWindowExW(hwnd, std::ptr::null_mut(), "SHELLDLL_DefView\0".encode_utf16().collect::<Vec<_>>().as_ptr(), std::ptr::null()) };
        if !view.is_null() {
            let worker = unsafe { FindWindowExW(std::ptr::null_mut(), hwnd, "WorkerW\0".encode_utf16().collect::<Vec<_>>().as_ptr(), std::ptr::null()) };
            // A disabled WorkerW still displays the panel, but Windows skips
            // it during hit testing. Only attach to an enabled shell surface.
            if !worker.is_null() && unsafe { IsWindowEnabled(worker) } != 0 {
                unsafe { *(data as *mut HWND) = worker; }
                return 0;
            }
        }
        1
    }
    unsafe {
        let progman = FindWindowW("Progman\0".encode_utf16().collect::<Vec<_>>().as_ptr(), std::ptr::null());
        if progman.is_null() { return Err("Windows desktop host was not found".into()); }
        // Prefer the enabled WorkerW after SHELLDLL_DefView. A disabled
        // wallpaper WorkerW can render the widget but swallows all mouse hit
        // tests, leaving the WebView live but unusable.
        let mut worker: HWND = std::ptr::null_mut();
        EnumWindows(Some(find_worker), &mut worker as *mut HWND as LPARAM);
        if !worker.is_null() { return Ok(worker); }
        let child_worker = FindWindowExW(progman, std::ptr::null_mut(), "WorkerW\0".encode_utf16().collect::<Vec<_>>().as_ptr(), std::ptr::null());
        if !child_worker.is_null() && IsWindowEnabled(child_worker) != 0 { return Ok(child_worker); }
        // Some Windows 11 builds expose only a disabled wallpaper WorkerW.
        // Progman is the enabled desktop root; parenting there keeps the
        // widget below normal app windows while retaining mouse hit testing.
        if IsWindowEnabled(progman) != 0 { return Ok(progman); }
        Err("No enabled Windows desktop surface was found".into())
    }
}

#[cfg(windows)]
fn attach_to_desktop(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::{
        Graphics::Gdi::ScreenToClient,
        UI::WindowsAndMessaging::{GetParent,GetWindowLongPtrW,GetWindowRect,IsWindow,SetParent,SetWindowLongPtrW,SetWindowPos,GWL_STYLE,HWND_TOP,SWP_FRAMECHANGED,WS_CHILD,WS_POPUP},
        Foundation::{POINT,RECT},
    };
    remove_window_chrome(window)?;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    if unsafe { IsWindow(hwnd.0) } == 0 { return Err("Dashlet's panel window was destroyed by the Windows shell".into()); }
    let parent = desktop_worker()?;
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd.0, &mut rect) == 0 { return Err("Could not read Dashlet window bounds".into()); }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let mut position = POINT { x: rect.left, y: rect.top };
        let style = GetWindowLongPtrW(hwnd.0, GWL_STYLE) as u32;
        SetWindowLongPtrW(hwnd.0, GWL_STYLE, ((style & !WS_POPUP) | WS_CHILD) as isize);
        SetParent(hwnd.0, parent);
        if GetParent(hwnd.0) != parent { return Err("Windows did not attach Dashlet to the desktop surface".into()); }
        if ScreenToClient(parent, &mut position) == 0 { return Err("Could not preserve Dashlet's screen position on the desktop".into()); }
        if SetWindowPos(hwnd.0, HWND_TOP, position.x, position.y, width, height, SWP_FRAMECHANGED) == 0 {
            return Err("Windows could not place Dashlet on the desktop surface".into());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn ensure_desktop_attachment(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetParent,IsWindow};
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    if unsafe { IsWindow(hwnd.0) } == 0 { return Err("Dashlet's panel window was destroyed by the Windows shell".into()); }
    let desktop = desktop_worker()?;
    if unsafe { GetParent(hwnd.0) } != desktop {
        attach_to_desktop(window)?;
    }
    Ok(())
}

#[cfg(windows)]
fn panel_window(app: &tauri::AppHandle) -> Option<WebviewWindow> {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;
    app.webview_windows().into_values().find(|window| {
        window.hwnd().map(|hwnd| unsafe { IsWindow(hwnd.0) != 0 }).unwrap_or(false)
    })
}

#[cfg(windows)]
fn recreate_desktop_panel(app: &tauri::AppHandle) -> Result<(), String> {
    let id = RECOVERED_WINDOW_ID.fetch_add(1, Ordering::Relaxed);
    let label = format!("recovered-{id}");
    let saved = load_settings(app.clone()).unwrap_or_default();
    *PENDING_PANEL_STARTUP.get_or_init(|| Mutex::new(None)).lock()
        .map_err(|_| "Panel recovery state is unavailable")? = Some((label.clone(), Instant::now()));
    let result = (|| {
        let window = tauri::WebviewWindowBuilder::new(app, label.clone(), panel_app_url())
            .title("dashlet")
            .inner_size(520.0, 650.0)
            .decorations(false)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .skip_taskbar(true)
            .transparent(true)
            .shadow(false)
            .visible(false)
            .build()
            .map_err(|e| e.to_string())?;
        if let Some((x, y)) = saved.position {
            set_panel_position_inner(&window, x, y)?;
        }
        attach_to_desktop(&window)?;
        Ok(())
    })();
    if result.is_err() { clear_pending_panel_startup(&label); }
    result
}

#[cfg(windows)]
fn detach_from_desktop(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::{
        UI::WindowsAndMessaging::{GetWindowLongPtrW,GetWindowRect,SetParent,SetWindowLongPtrW,SetWindowPos,GWL_STYLE,HWND_TOP,SWP_FRAMECHANGED,WS_CHILD,WS_POPUP},
        Foundation::RECT,
    };
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd.0, &mut rect) == 0 { return Err("Could not read desktop panel bounds".into()); }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        SetParent(hwnd.0, std::ptr::null_mut());
        let style = GetWindowLongPtrW(hwnd.0, GWL_STYLE) as u32;
        SetWindowLongPtrW(hwnd.0, GWL_STYLE, ((style & !WS_CHILD) | WS_POPUP) as isize);
        if SetWindowPos(hwnd.0, HWND_TOP, rect.left, rect.top, width, height, SWP_FRAMECHANGED) == 0 {
            return Err("Windows could not restore the panel window".into());
        }
    }
    Ok(())
}

fn show_panel(app: &tauri::AppHandle) {
    #[cfg(windows)]
    START_HIDDEN.store(false, Ordering::Release);
    #[cfg(windows)] let window = panel_window(app);
    #[cfg(not(windows))] let window = app.get_webview_window("main");
    if let Some(window) = window {
        #[cfg(windows)]
        if pending_panel_startup(window.label()).is_some() { return; }
        #[cfg(windows)]
        if !PANEL_PINNED.load(Ordering::Acquire) { let _ = place_popup(&window, last_tray_rect()); }
        let _ = window.show();
        let _ = window.set_focus();
    } else {
        let app = app.clone();
        std::thread::spawn(move || {
            let builder = tauri::WebviewWindowBuilder::new(&app, "main", panel_app_url())
                .title("dashlet").inner_size(370.0,540.0).visible(false).decorations(false).resizable(false).maximizable(false).minimizable(false).skip_taskbar(true).transparent(true).shadow(false);
            if let Ok(window) = builder.build() {
                #[cfg(windows)] { let _ = place_popup(&window,last_tray_rect()); }
                let _ = window.show();
                let _ = window.set_focus();
            }
        });
    }
}

#[cfg(not(windows))]
fn toggle_panel(app: &tauri::AppHandle) {
    #[cfg(windows)] let window = panel_window(app);
    #[cfg(not(windows))] let window = app.get_webview_window("main");
    if let Some(window) = window {
        if window.is_visible().unwrap_or(false) { let _ = window.hide(); }
        else { let _ = window.show(); let _ = window.set_focus(); }
    }
}

#[cfg(windows)]
fn place_popup(window: &WebviewWindow, tray_rect: Option<tauri::Rect>) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOCOPYBITS, SWP_NOACTIVATE, SWP_NOSIZE,
        SWP_NOOWNERZORDER, SWP_NOZORDER,
    };
    use tauri::PhysicalPosition;

    remove_window_chrome(window)?;

    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let tray_position = tray_rect.map(|rect| rect.position.to_physical::<i32>(scale));
    let tray_size = tray_rect.map(|rect| rect.size.to_physical::<u32>(scale));
    let current_position = window.outer_position().ok();
    let tray_center = tray_position.zip(tray_size).map(|(position, size)| {
        PhysicalPosition::new(position.x + size.width as i32 / 2, position.y + size.height as i32 / 2)
    });
    let monitors = window.available_monitors().map_err(|e| e.to_string())?;
    let monitor = tray_center
        .and_then(|point| monitors.iter().find(|monitor| {
            let area = monitor.work_area();
            point.x >= area.position.x
                && point.y >= area.position.y
                && point.x < area.position.x + area.size.width as i32
                && point.y < area.position.y + area.size.height as i32
        }))
        .or_else(|| {
            let point = current_position?;
            monitors.iter().find(|monitor| {
                let area = monitor.work_area();
                point.x >= area.position.x
                    && point.y >= area.position.y
                    && point.x < area.position.x + area.size.width as i32
                    && point.y < area.position.y + area.size.height as i32
            })
        })
        .or_else(|| {
            let primary_position = window.primary_monitor().ok().flatten()?.position().to_owned();
            monitors.iter().find(|m| m.position() == &primary_position)
        })
        .or_else(|| monitors.first())
        .ok_or_else(|| "No monitor is available for the Dashlet popup".to_string())?;

    let area = monitor.work_area();
    let outer = window.outer_size().map_err(|e| e.to_string())?;
    let width = outer.width.min(area.size.width) as i32;
    let height = outer.height.min(area.size.height) as i32;
    let left = area.position.x;
    let top = area.position.y;
    let right = left + area.size.width as i32;
    let bottom = top + area.size.height as i32;
    let (mut x, mut y) = if let Some((position, size)) = tray_position.zip(tray_size) {
        let center_x = position.x + size.width as i32 / 2;
        let center_y = position.y + size.height as i32 / 2;
        let x = center_x - width / 2;
        let y = if center_y > top + (bottom - top) / 2 {
            position.y - height
        } else {
            position.y + size.height as i32
        };
        (x, y)
    } else {
        (right - width - 8, bottom - height)
    };
    x = x.clamp(left, (right - width).max(left));
    y = y.clamp(top, (bottom - height).max(top));
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    if unsafe {
        SetWindowPos(
            hwnd.0,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS,
        )
    } == 0
    {
        return Err("Windows could not place the Dashlet popup".into());
    }
    redraw_window(hwnd.0);
    Ok(())
}

#[cfg(windows)]
fn redraw_window(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Graphics::Gdi::{
        RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW,
    };

    unsafe {
        RedrawWindow(
            hwnd,
            std::ptr::null(),
            std::ptr::null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
}

#[cfg(windows)]
fn borderless_panel_style(style: u32) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WS_CAPTION, WS_THICKFRAME, WS_MINIMIZEBOX, WS_MAXIMIZEBOX, WS_SYSMENU,
    };
    style & !(WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU)
}

#[cfg(windows)]
fn panel_extended_style(style:u32,expose_for_ui_test:bool)->u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{WS_EX_TOOLWINDOW,WS_EX_APPWINDOW};
    if expose_for_ui_test {(style | WS_EX_APPWINDOW) & !WS_EX_TOOLWINDOW}
    else {(style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW}
}

#[cfg(windows)]
fn expose_panel_for_ui_test()->bool {
    cfg!(debug_assertions) && std::env::var_os("DASHLET_UI_TEST_WINDOW").is_some()
}

#[cfg(windows)]
unsafe extern "system" fn panel_style_subclass(
    hwnd: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    use windows_sys::Win32::UI::{
        Shell::DefSubclassProc,
        WindowsAndMessaging::{GWL_STYLE, GWL_EXSTYLE, STYLESTRUCT, WM_STYLECHANGING, WM_NCPAINT, WM_NCACTIVATE},
    };
    // Tao regenerates native styles from its cached window flags on state
    // changes. Keep caption pixels out of our transparent client surface.
    if message == WM_STYLECHANGING && wparam as i32 == GWL_STYLE && lparam != 0 {
        let styles = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
        styles.styleNew = borderless_panel_style(styles.styleNew);
    }
    if message == WM_STYLECHANGING && wparam as i32 == GWL_EXSTYLE && lparam != 0 {
        let styles = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
        styles.styleNew = panel_extended_style(styles.styleNew,expose_panel_for_ui_test());
    }
    if message == WM_NCPAINT { return 0; }
    // Let Tao process activation and focus, but tell DefWindowProc not to
    // paint a native frame behind the transparent WebView.
    let lparam = if message == WM_NCACTIVATE { -1 } else { lparam };
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

#[cfg(windows)]
fn remove_window_chrome(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
        WS_CHILD, WS_POPUP,
    };
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    let native_handle = hwnd.0 as isize;
    // Subclasses must be installed on the thread that owns the native window.
    window.run_on_main_thread(move || unsafe {
        windows_sys::Win32::UI::Shell::SetWindowSubclass(
            native_handle as _, Some(panel_style_subclass), 0x44415348, 0,
        );
    }).map_err(|e| e.to_string())?;
    unsafe {
        let old_style = GetWindowLongPtrW(hwnd.0, GWL_STYLE) as u32;
        let mut style = borderless_panel_style(old_style);
        if style & WS_CHILD == 0 { style |= WS_POPUP; }
        let old_ex_style = GetWindowLongPtrW(hwnd.0, GWL_EXSTYLE) as u32;
        let ex_style = panel_extended_style(old_ex_style,expose_panel_for_ui_test());
        if style != old_style || ex_style != old_ex_style {
            SetWindowLongPtrW(hwnd.0, GWL_STYLE, style as isize);
            SetWindowLongPtrW(hwnd.0, GWL_EXSTYLE, ex_style as isize);
            if SetWindowPos(
                hwnd.0,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
            ) == 0 {
                return Err("Windows could not apply the borderless panel style".into());
            }
            redraw_window(hwnd.0);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn accept_tray_toggle() -> bool {
    let now = Instant::now();
    let Ok(mut last) = LAST_TRAY_TOGGLE.get_or_init(|| Mutex::new(None)).lock() else { return true; };
    if last.is_some_and(|previous| now.duration_since(previous) < std::time::Duration::from_millis(350)) {
        return false;
    }
    *last = Some(now);
    true
}

#[cfg(windows)]
fn toggle_tray_popup(app: &tauri::AppHandle, rect: tauri::Rect) {
    START_HIDDEN.store(false, Ordering::Release);
    if PANEL_PINNED.load(Ordering::Acquire) {
        if let Some(window) = panel_window(app) {
            if !window.is_visible().unwrap_or(false) { let _ = present_panel(&window, false); }
        }
        return;
    }
    if !accept_tray_toggle() { return; }
    suppress_popup_dismissal();
    if let Ok(mut last) = LAST_TRAY_RECT.get_or_init(|| Mutex::new(None)).lock() { *last = Some(rect.clone()); }
    if let Some(window) = panel_window(app) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            if !PANEL_PINNED.load(Ordering::Acquire) {
                let _ = place_popup(&window, Some(rect));
            }
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

#[cfg(windows)]
fn show_tray_popup(app: &tauri::AppHandle, rect: tauri::Rect) {
    TRAY_HOVER_GENERATION.fetch_add(1, Ordering::AcqRel);
    START_HIDDEN.store(false, Ordering::Release);
    if let Ok(mut last) = LAST_TRAY_RECT.get_or_init(|| Mutex::new(None)).lock() { *last = Some(rect.clone()); }
    if let Some(window) = panel_window(app) {
        if !PANEL_PINNED.load(Ordering::Acquire) {
            let _ = place_popup(&window, Some(rect));
        }
        // Keep Tao's VISIBLE flag in sync: a native-only show makes its later
        // hide() a no-op when the cached flag still says the panel is hidden.
        if !window.is_visible().unwrap_or(false) { let _ = window.show(); }
        if !PANEL_PINNED.load(Ordering::Acquire) {
            // Showing an already-visible popup does not raise it. Hover should
            // reveal it above normal apps without changing the persistent pin
            // mode. The raise itself does not activate the window.
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            };
            if let Ok(hwnd) = window.hwnd() {
                if unsafe { SetWindowPos(hwnd.0, HWND_TOP, 0, 0, 0, 0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) } == 0 {
                    eprintln!("Windows could not show the tray hover popup: {}", std::io::Error::last_os_error());
                }
            }
        }
    }
    dismiss_tray_hover(app);
}

#[cfg(windows)]
fn dismiss_tray_hover(app: &tauri::AppHandle) {
    use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect}};
    let generation = TRAY_HOVER_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        // Track the whole hover session, including icon -> panel -> elsewhere.
        // A non-activating popup may never receive a focus-loss event, and the
        // tray backend need not deliver Leave after a stationary pointer.
        loop {
            if TRAY_HOVER_GENERATION.load(Ordering::Acquire) != generation || PANEL_PINNED.load(Ordering::Acquire) { return; }
            let Some(window) = panel_window(&app) else { return; };
            if !window.is_visible().unwrap_or(false) { return; }
            let Ok(hwnd) = window.hwnd() else { return; };
            let mut cursor = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            let mut bounds = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if unsafe { GetCursorPos(&mut cursor) == 0 || GetWindowRect(hwnd.0, &mut bounds) == 0 } { return; }
            let inside_window = cursor.x >= bounds.left && cursor.x < bounds.right
                && cursor.y >= bounds.top && cursor.y < bounds.bottom;
            let inside_tray = last_tray_rect().is_some_and(|rect| {
                let position = rect.position.to_physical::<i32>(window.scale_factor().unwrap_or(1.0));
                let size = rect.size.to_physical::<u32>(window.scale_factor().unwrap_or(1.0));
                point_in_monitor_bounds(cursor.x, cursor.y, position, size)
            });
            if !inside_window && !inside_tray && !PANEL_DIALOG_OPEN.load(Ordering::Acquire) {
                // Re-entry supersedes this session even if it happened while the
                // native bounds were being sampled.
                if TRAY_HOVER_GENERATION.load(Ordering::Acquire) == generation { let _ = window.hide(); }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

#[cfg(windows)]
fn last_tray_rect() -> Option<tauri::Rect> {
    LAST_TRAY_RECT.get().and_then(|r| r.lock().ok()).and_then(|r| r.clone())
}

#[cfg(windows)]
fn suppress_popup_dismissal() {
    SUPPRESS_POPUP_DISMISS.store(true, Ordering::Release);
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        SUPPRESS_POPUP_DISMISS.store(false, Ordering::Release);
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launched_at_login = std::env::args().any(|argument| argument == "--autostart");
    #[cfg(windows)]
    START_HIDDEN.store(launched_at_login, Ordering::Release);
    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_panel(app);
        }));
    }
    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![system_probe, complete_panel_startup, shortcut_status, start_at_login_status, set_start_at_login, set_monitor_settings_open, set_master_volume, set_master_mute, audio_devices, audio_sessions, set_mixer_volume, set_mixer_mute, check_for_updates, install_update, open_media_source, media_key, control_media, set_pin_mode, set_panel_size, fit_panel_height, set_panel_position, get_panel_position, position_has_connected_monitor, load_settings, save_settings, set_popup_dialog, hide_popup, open_recycle_bin, empty_recycle_bin])
        .setup(move |app| {
            let saved=load_settings(app.handle().clone()).unwrap_or_default();
            shortcuts::initialize(app.handle(),&saved.shortcut);
            sampler::start(app.handle().clone(),&saved);
            #[cfg(windows)]
            if cfg!(debug_assertions) && std::env::var_os("DASHLET_KEEP_POPUP_OPEN").is_some() {
                PANEL_DIALOG_OPEN.store(true, Ordering::Release);
            }
            let show = MenuItem::with_id(app, "show", "Show Dashlet", true, None::<&str>)?;
            let recover = MenuItem::with_id(app, "recover", "Recover panel as popup", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &recover, &quit])?;
            TrayIconBuilder::new()
                .icon(tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))?)
                .menu(&menu)
                .tooltip("Dashlet")
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_panel(app),
                    "recover" => {
                        #[cfg(windows)]
                        START_HIDDEN.store(false, Ordering::Release);
                        #[cfg(windows)] let window = panel_window(app);
                        #[cfg(not(windows))] let window = app.get_webview_window("main");
                        if let Some(window) = window { let _ = window.emit("recover-panel", ()); }
                        else { show_panel(app); }
                    },
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    match event {
                        #[cfg(windows)] TrayIconEvent::Enter { rect, .. } => { if load_settings(tray.app_handle().clone()).map(|s| s.show_on_hover).unwrap_or(true) { show_tray_popup(tray.app_handle(), rect); } },
                        #[cfg(windows)] TrayIconEvent::Leave { .. } => dismiss_tray_hover(tray.app_handle()),
                        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } => {
                            #[cfg(windows)] toggle_tray_popup(tray.app_handle(), rect);
                            #[cfg(not(windows))] toggle_panel(tray.app_handle());
                        }
                        _ => {}
                    }
                })
                .build(app)?;
            #[cfg(windows)] {
                if let Some(window) = app.get_webview_window("main") {
                    window.set_decorations(false)?;
                    window.set_shadow(false)?;
                    window.set_skip_taskbar(true)?;
                    remove_window_chrome(&window)?;
                    #[cfg(debug_assertions)]
                    if std::env::var_os("DASHLET_UI_TEST_WINDOW").is_some() { window.set_skip_taskbar(false)?; }
                    place_popup(&window, None)?;
                    let panel = window.clone();
                    if !launched_at_login {
                        window.run_on_main_thread(move || { let _ = panel.show(); })?;
                    }
                }
                let app_handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    if !PANEL_PINNED.load(Ordering::Acquire) { continue; }
                    if let Some(window) = panel_window(&app_handle) {
                        if let Some(started) = pending_panel_startup(window.label()) {
                            if started.elapsed() >= std::time::Duration::from_secs(15) {
                                // A failed document must remain recoverable through the
                                // tray rather than leaving an invisible pending panel.
                                clear_pending_panel_startup(window.label());
                                eprintln!("Dashlet recovery did not finish initializing within 15 seconds");
                                let _ = present_panel(&window, false);
                            }
                            continue;
                        }
                        if DESKTOP_PINNED.load(Ordering::Acquire) && ensure_desktop_attachment(&window).is_err() {
                            let hwnd_valid = window.hwnd().map(|hwnd| unsafe {
                                windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd.0) != 0
                            }).unwrap_or(false);
                            if !hwnd_valid { let _ = recreate_desktop_panel(&app_handle); }
                        }
                        let _ = keep_pinned_panel_in_work_area(&window);
                    } else {
                        if DESKTOP_PINNED.load(Ordering::Acquire) { let _ = recreate_desktop_panel(&app_handle); }
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(windows)]
            if matches!(event, tauri::WindowEvent::ScaleFactorChanged { .. })
                && PANEL_PINNED.load(Ordering::Acquire)
            {
                let app = window.app_handle().clone();
                let label = window.label().to_string();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if PANEL_PINNED.load(Ordering::Acquire) {
                        if let Some(window) = app.get_webview_window(&label) { let _ = keep_pinned_panel_in_work_area(&window); }
                    }
                });
            }
            #[cfg(windows)]
            if matches!(event, tauri::WindowEvent::Focused(false))
                && popup_should_dismiss(
                    PANEL_PINNED.load(Ordering::Acquire),
                    PANEL_DIALOG_OPEN.load(Ordering::Acquire),
                    cfg!(debug_assertions) && std::env::var_os("DASHLET_KEEP_POPUP_OPEN").is_some(),
                )
            {
                let window = window.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    if popup_should_dismiss(
                        PANEL_PINNED.load(Ordering::Acquire),
                        PANEL_DIALOG_OPEN.load(Ordering::Acquire),
                        SUPPRESS_POPUP_DISMISS.load(Ordering::Acquire)
                            || (cfg!(debug_assertions) && std::env::var_os("DASHLET_KEEP_POPUP_OPEN").is_some()),
                    ) { let _ = window.hide(); }
                });
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Dashlet");
}

#[cfg(test)]
mod milestone_three_tests {
    use super::*;

    #[test]
    fn recovery_opens_the_same_application_root_as_normal_startup() {
        let tauri::WebviewUrl::App(path) = panel_app_url() else { panic!("Panel must use local assets"); };
        // Tauri normalizes exactly this path to /. A query-suffixed path would
        // navigate to /index.html and produce SvelteKit's 404 page.
        assert_eq!(path, std::path::Path::new("index.html"));
        assert_eq!(panel_app_url(), tauri::WebviewUrl::default());
    }

    #[cfg(windows)]
    #[test]
    fn stale_document_readiness_cannot_reveal_a_new_recovery_window() {
        *PENDING_PANEL_STARTUP.get_or_init(|| Mutex::new(None)).lock().unwrap() =
            Some(("recovered-new".into(), Instant::now()));
        assert!(pending_panel_startup("recovered-new").is_some());
        assert!(pending_panel_startup("main").is_none());
        assert!(!clear_pending_panel_startup("recovered-old"));
        assert!(pending_panel_startup("recovered-new").is_some());
        assert!(clear_pending_panel_startup("recovered-new"));
        assert!(pending_panel_startup("recovered-new").is_none());
    }

    #[test]
    fn invalid_media_action_is_rejected_before_any_native_control() {
        let result=tauri::async_runtime::block_on(control_media("invalid".into()));
        assert_eq!(result,Err("Unknown media action".into()));
    }

    #[test]
    fn media_source_target_only_accepts_a_single_application_id() {
        assert!(media_source_target("").is_err());
        assert!(media_source_target(r"App\Name").is_err());
        assert_eq!(
            media_source_target("Contoso.Player_abc!App").unwrap(),
            "shell:AppsFolder\\Contoso.Player_abc!App\0"
                .encode_utf16()
                .collect::<Vec<_>>()
        );
        assert_eq!(
            media_source_target("NoSuchMediaApp.exe").unwrap(),
            "NoSuchMediaApp.exe\0".encode_utf16().collect::<Vec<_>>()
        );
    }


    #[cfg(windows)]
    #[test]
    fn panel_extended_styles_stay_tray_only_without_losing_topmost_or_transparency() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{WS_EX_APPWINDOW,WS_EX_TOOLWINDOW,WS_EX_TOPMOST,WS_EX_LAYERED};
        let state=WS_EX_APPWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED;
        let normal=panel_extended_style(state,false);
        assert_eq!(normal & WS_EX_APPWINDOW,0);
        assert_ne!(normal & WS_EX_TOOLWINDOW,0);
        assert_eq!(normal & (WS_EX_TOPMOST | WS_EX_LAYERED),state & (WS_EX_TOPMOST | WS_EX_LAYERED));
        assert_eq!(panel_extended_style(normal,false),normal);
        let test=panel_extended_style(normal,true);
        assert_ne!(test & WS_EX_APPWINDOW,0);
        assert_eq!(test & WS_EX_TOOLWINDOW,0);
    }

    #[test]
    fn existing_v2_settings_gain_shortcut_without_losing_preferences() {
        let legacy:UserSettings=serde_json::from_str(r##"{"version":2,"tint":"#25ef3c","hidden":["cpu"]}"##).unwrap();
        let restored=normalize_settings(legacy);
        assert_eq!(restored.shortcut,"Ctrl+Alt+D");
        assert_eq!(restored.tint,"#25ef3c");
        assert_eq!(restored.hidden,vec!["cpu"]);
        let disabled:UserSettings=serde_json::from_str(r#"{"version":2,"shortcut":""}"#).unwrap();
        assert_eq!(normalize_settings(disabled).shortcut,"");
    }

    #[test]
    fn browser_dpi_sizes_complete_panel_in_native_pixels() {
        for dpi in [1.0,1.25,1.5,2.0] {
            for (width,height) in [(370.0,403.0),(520.0,531.0),(370.0,675.0)] {
                let (size,fit)=panel_content_fit(width,height,dpi,tauri::PhysicalSize::new(2560,1392)).unwrap();
                assert_eq!(fit,1.0);
                assert_eq!(size.width,(width*dpi).ceil() as u32);
                assert_eq!(size.height,(height*dpi).ceil() as u32);
            }
        }
    }

    #[test]
    fn settings_fit_small_work_area_without_clipping_at_high_dpi() {
        let (size,fit)=panel_content_fit(370.0,675.0,2.0,tauri::PhysicalSize::new(1920,1032)).unwrap();
        assert!(fit<1.0);
        assert_eq!(size.height,1032);
        assert!(370.0*fit*2.0<=size.width as f64);
        assert!(675.0*fit*2.0<=size.height as f64+0.001);
        assert!(panel_content_fit(370.0,f64::NAN,1.0,tauri::PhysicalSize::new(1920,1032)).is_err());
        assert!(panel_content_fit(370.0,675.0,0.0,tauri::PhysicalSize::new(1920,1032)).is_err());
    }

    #[test]
    fn dragging_past_secondary_outer_edge_stays_on_secondary() {
        let secondary=(tauri::PhysicalPosition::new(-1920,121),tauri::PhysicalSize::new(1920,1080));
        let primary=(tauri::PhysicalPosition::new(0,0),tauri::PhysicalSize::new(2560,1440));
        for x in [-1921,-2500,i32::MIN] {
            assert!(distance_to_monitor_bounds(x,500,secondary.0,secondary.1)<distance_to_monitor_bounds(x,500,primary.0,primary.1));
            assert_eq!(clamp_window_position(x,500,secondary.0,tauri::PhysicalSize::new(1920,1032),tauri::PhysicalSize::new(520,531)),(-1920,500));
        }
    }

    #[test]
    fn nearest_monitor_distance_handles_gaps_and_extreme_coordinates() {
        let left=tauri::PhysicalPosition::new(-1920,121);
        let size=tauri::PhysicalSize::new(1920,1080);
        assert_eq!(distance_to_monitor_bounds(-100,500,left,size),0);
        assert_eq!(distance_to_monitor_bounds(-1921,120,left,size),2);
        assert!(distance_to_monitor_bounds(i32::MAX,i32::MAX,left,size)>0);
    }

    #[cfg(windows)]
    #[test]
    fn panel_style_blocks_restored_caption_without_changing_parent_mode() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        for mode in [WS_CHILD, WS_POPUP] {
            let restored = mode | WS_VISIBLE | WS_CLIPSIBLINGS | WS_OVERLAPPEDWINDOW;
            let cleaned = borderless_panel_style(restored);
            assert_eq!(cleaned & WS_OVERLAPPEDWINDOW, 0);
            assert_eq!(cleaned & (mode | WS_VISIBLE | WS_CLIPSIBLINGS), mode | WS_VISIBLE | WS_CLIPSIBLINGS);
        }
    }

    #[cfg(windows)]
    #[test]
    fn desktop_host_selection_never_returns_a_disabled_window() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
        let host = desktop_worker().expect("an enabled desktop host should be available");
        assert_ne!(unsafe { IsWindowEnabled(host) }, 0);
    }

    #[cfg(windows)]
    #[test]
    fn stale_focus_loss_does_not_dismiss_a_newly_pinned_panel() {
        assert!(!popup_should_dismiss(true, false, false));
        assert!(!popup_should_dismiss(false, true, false));
        assert!(!popup_should_dismiss(false, false, true));
        assert!(popup_should_dismiss(false, false, false));
    }

    #[test]
    fn migrates_v1_drive_selection_without_losing_visibility_choice() {
        let legacy = UserSettings { version:1, drives:vec!["D: (Data)".into()], ..UserSettings::default() };
        let migrated = normalize_settings(legacy);
        assert_eq!(migrated.version,3);
        assert!(!migrated.all_drives);
        assert_eq!(migrated.drives,vec!["D: (Data)"]);
    }

    #[test]
    fn preserves_explicitly_empty_custom_drive_selection() {
        let custom = UserSettings { version:2, all_drives:false, drives:vec![], ..UserSettings::default() };
        let normalized = normalize_settings(custom);
        assert!(!normalized.all_drives);
        assert!(normalized.drives.is_empty());
    }

    #[test]
    fn clamps_panel_inside_negative_origin_work_area_above_taskbar() {
        let (x,y)=clamp_window_position(
            -2400, 900,
            tauri::PhysicalPosition::new(-1920,40),
            tauri::PhysicalSize::new(1920,1040),
            tauri::PhysicalSize::new(370,540),
        );
        assert_eq!((x,y),(-1920,540));
    }

    #[test]
    fn clamps_saved_position_back_to_a_remaining_monitor() {
        let (x,y)=clamp_window_position(
            2560, 900,
            tauri::PhysicalPosition::new(-1920,40),
            tauri::PhysicalSize::new(1920,1040),
            tauri::PhysicalSize::new(520,650),
        );
        assert_eq!((x,y),(-520,430));
    }

    #[test]
    fn keeps_panel_origin_visible_when_panel_exceeds_work_area() {
        let (x,y)=clamp_window_position(
            5000, 5000,
            tauri::PhysicalPosition::new(100,200),
            tauri::PhysicalSize::new(320,400),
            tauri::PhysicalSize::new(520,650),
        );
        assert_eq!((x,y),(100,200));
    }

    #[test]
    fn resizes_panel_with_physical_work_area_at_different_dpi_scales() {
        let current = tauri::PhysicalSize::new(1600,1200);
        let work_area = tauri::PhysicalSize::new(1200,900);
        for scale in [1.0,1.25,1.5,2.0] {
            let (width,height)=logical_size_inside_work_area(current,work_area,scale);
            assert!((width*scale-1200.0).abs()<0.01);
            assert!((height*scale-900.0).abs()<0.01);
        }
    }

    #[test]
    fn distinguishes_connected_and_removed_monitor_origins() {
        let primary_position = tauri::PhysicalPosition::new(0, 0);
        let primary_size = tauri::PhysicalSize::new(2560, 1440);
        let left_position = tauri::PhysicalPosition::new(-1920, 121);
        let left_size = tauri::PhysicalSize::new(1920, 1080);
        assert!(point_in_monitor_bounds(2182, 989, primary_position, primary_size));
        assert!(point_in_monitor_bounds(-1200, 500, left_position, left_size));
        assert!(!point_in_monitor_bounds(5000, 1000, primary_position, primary_size));
    }

    #[test]
    fn atomically_replaces_saved_settings_file() {
        let unique=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("dashlet-settings-test-{}-{unique}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path=dir.join("settings.json");
        let mut settings=UserSettings::default();
        settings.mode="desktop".into();
        settings.position=Some((140,250));
        persist_settings(&path,&settings).unwrap();
        settings.tint="#be3344".into();
        persist_settings(&path,&settings).unwrap();
        let restored:UserSettings=serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(restored.tint,"#be3344");
        let restored=normalize_settings(restored);
        assert_eq!(restored.tint,"#be3344");
        assert_eq!(restored.mode,"desktop");
        assert_eq!(restored.position,Some((140,250)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
