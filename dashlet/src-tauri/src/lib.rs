use serde::Serialize;
use sysinfo::{Disks, System};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WebviewWindow,
};
use std::sync::{Mutex, OnceLock};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static SYSTEM: OnceLock<Mutex<System>> = OnceLock::new();
#[cfg(windows)]
static DESKTOP_PINNED: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static PANEL_PINNED: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static SUPPRESS_POPUP_DISMISS: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static PANEL_DIALOG_OPEN: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static RECOVERED_WINDOW_ID: AtomicUsize = AtomicUsize::new(1);

#[derive(Serialize)]
struct Drive { name: String, total: u64, available: u64 }

#[derive(Serialize)]
struct Probe {
    cpu_percent: f32,
    memory_used: u64,
    memory_total: u64,
    drives: Vec<Drive>,
    media: MediaStatus,
    audio: AudioStatus,
    recycle_bin: BinStatus,
}

#[derive(Serialize)]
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

#[tauri::command]
fn control_media(action: String) -> Result<(), String> {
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

#[derive(Serialize)]
struct AudioStatus { volume: f32, muted: bool, available: bool, message: String }

#[cfg(windows)]
fn with_audio<T>(f: impl FnOnce(&windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume) -> windows::core::Result<T>) -> windows::core::Result<T> {
    use windows::Win32::{Media::Audio::{eConsole,eRender,IMMDeviceEnumerator}, System::Com::{CoCreateInstance,CoInitializeEx,CLSCTX_ALL,COINIT_MULTITHREADED}};
    use windows::core::GUID;
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let already_initialized = init == windows::core::HRESULT(0x80010106u32 as i32);
        if init.is_err() && !already_initialized { return Err(windows::core::Error::from_hresult(init)); }
        let result = (|| {
            let clsid = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&clsid, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let endpoint = device.Activate::<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume>(CLSCTX_ALL, None)?;
            f(&endpoint)
        })();
        if !already_initialized { windows::Win32::System::Com::CoUninitialize(); }
        result
    }
}

#[cfg(windows)]
fn audio_status() -> AudioStatus {
    match with_audio(|ep| unsafe { Ok(AudioStatus { volume:ep.GetMasterVolumeLevelScalar()?, muted:ep.GetMute()?.as_bool(), available:true, message:"Default output".into() }) }) {
        Ok(s) => s,
        Err(e) => AudioStatus { volume:0.0, muted:false, available:false, message:e.to_string() },
    }
}
#[cfg(not(windows))]
fn audio_status() -> AudioStatus { AudioStatus { volume:0.0, muted:false, available:false, message:"Not supported".into() } }

#[tauri::command]
fn set_master_volume(volume: f32) -> Result<(), String> {
    #[cfg(windows)] { with_audio(|ep| unsafe { ep.SetMasterVolumeLevelScalar(volume.clamp(0.0,1.0), std::ptr::null()) }).map_err(|e| e.to_string()) }
    #[cfg(not(windows))] { let _=volume; Err("Not supported".into()) }
}
#[tauri::command]
fn set_master_mute(muted: bool) -> Result<(), String> {
    #[cfg(windows)] { with_audio(|ep| unsafe { ep.SetMute(muted, std::ptr::null()) }).map_err(|e| e.to_string()) }
    #[cfg(not(windows))] { let _=muted; Err("Not supported".into()) }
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

#[derive(Serialize)]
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
fn system_probe() -> Probe {
    let system = SYSTEM.get_or_init(|| Mutex::new(System::new_all()));
    let mut sys = system.lock().expect("system sampler poisoned");
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let disks = Disks::new_with_refreshed_list();
    Probe {
        cpu_percent: sys.global_cpu_usage(),
        memory_used: sys.used_memory(),
        memory_total: sys.total_memory(),
        drives: disks.list().iter().map(|d| Drive {
            name: format!("{} ({})", d.mount_point().display(), d.name().to_string_lossy()),
            total: d.total_space(), available: d.available_space(),
        }).collect(),
        media: current_media(),
        audio: audio_status(),
        recycle_bin: bin_status(),
    }
}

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
            window.set_always_on_top(false).map_err(|e| e.to_string())?;
            #[cfg(windows)] {
                attach_to_desktop(&window)?;
                DESKTOP_PINNED.store(true, Ordering::Release);
                PANEL_PINNED.store(true, Ordering::Release);
            }
            Ok(())
        },
        "top" => {
            #[cfg(windows)] {
                DESKTOP_PINNED.store(false, Ordering::Release);
                detach_from_desktop(&window)?;
                PANEL_PINNED.store(true, Ordering::Release);
            }
            window.set_always_on_top(true).map_err(|e| e.to_string())
        },
        "popup" => {
            #[cfg(windows)] {
                DESKTOP_PINNED.store(false, Ordering::Release);
                detach_from_desktop(&window)?;
                PANEL_PINNED.store(false, Ordering::Release);
            }
            window.set_always_on_top(false).map_err(|e| e.to_string())
        },
        _ => return Err("Unknown pin mode".into()),
    }.map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_panel_size(window: WebviewWindow, minimal: bool) -> Result<(), String> {
    #[cfg(windows)] suppress_popup_dismissal();
    let size = if minimal {
        tauri::LogicalSize::new(370.0, 610.0)
    } else {
        tauri::LogicalSize::new(520.0, 900.0)
    };
    window.set_size(size).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if !PANEL_PINNED.load(Ordering::Acquire) {
        place_popup(&window, None)?;
    }
    Ok(())
}

#[cfg(windows)]
fn desktop_worker() -> Result<windows_sys::Win32::Foundation::HWND, String> {
    use windows_sys::Win32::{Foundation::{HWND, LPARAM}, UI::WindowsAndMessaging::{EnumWindows,FindWindowExW,FindWindowW,SendMessageTimeoutW,SMTO_NORMAL}};
    unsafe extern "system" fn find_worker(hwnd: HWND, data: LPARAM) -> i32 {
        use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW;
        let view = unsafe { FindWindowExW(hwnd, std::ptr::null_mut(), "SHELLDLL_DefView\0".encode_utf16().collect::<Vec<_>>().as_ptr(), std::ptr::null()) };
        if !view.is_null() {
            let worker = unsafe { FindWindowExW(std::ptr::null_mut(), hwnd, "WorkerW\0".encode_utf16().collect::<Vec<_>>().as_ptr(), std::ptr::null()) };
            if !worker.is_null() { unsafe { *(data as *mut HWND) = worker; } return 0; }
        }
        1
    }
    unsafe {
        let progman = FindWindowW("Progman\0".encode_utf16().collect::<Vec<_>>().as_ptr(), std::ptr::null());
        if progman.is_null() { return Err("Windows desktop host was not found".into()); }
        let mut result = 0usize;
        SendMessageTimeoutW(progman, 0x052C, 0xD, 1, SMTO_NORMAL, 1000, &mut result);
        // Current Windows 11 builds create the empty wallpaper surface as a
        // WorkerW child of Progman. Older builds expose it as a top-level
        // sibling after the window containing SHELLDLL_DefView.
        let child_worker = FindWindowExW(progman, std::ptr::null_mut(), "WorkerW\0".encode_utf16().collect::<Vec<_>>().as_ptr(), std::ptr::null());
        if !child_worker.is_null() { return Ok(child_worker); }
        let mut worker: HWND = std::ptr::null_mut();
        EnumWindows(Some(find_worker), &mut worker as *mut HWND as LPARAM);
        if worker.is_null() { return Err("Desktop WorkerW surface was not found".into()); }
        Ok(worker)
    }
}

#[cfg(windows)]
fn attach_to_desktop(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::{
        UI::WindowsAndMessaging::{GetParent,GetWindowLongPtrW,GetWindowRect,IsWindow,SetParent,SetWindowLongPtrW,SetWindowPos,GWL_STYLE,HWND_TOP,SWP_FRAMECHANGED,SWP_SHOWWINDOW,WS_CHILD,WS_POPUP},
        Foundation::RECT,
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
        let style = GetWindowLongPtrW(hwnd.0, GWL_STYLE) as u32;
        SetWindowLongPtrW(hwnd.0, GWL_STYLE, ((style & !WS_POPUP) | WS_CHILD) as isize);
        SetParent(hwnd.0, parent);
        if GetParent(hwnd.0) != parent { return Err("Windows did not attach Dashlet to the desktop surface".into()); }
        if SetWindowPos(hwnd.0, HWND_TOP, 40, 40, width, height, SWP_FRAMECHANGED | SWP_SHOWWINDOW) == 0 {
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
    let window = tauri::WebviewWindowBuilder::new(
        app,
        label,
        tauri::WebviewUrl::App("index.html?desktop=1".into()),
    )
    .title("dashlet")
    .inner_size(520.0, 900.0)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|e| e.to_string())?;
    attach_to_desktop(&window)?;
    Ok(())
}

#[cfg(windows)]
fn detach_from_desktop(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::{
        UI::WindowsAndMessaging::{GetWindowLongPtrW,GetWindowRect,SetParent,SetWindowLongPtrW,SetWindowPos,GWL_STYLE,HWND_TOP,SWP_FRAMECHANGED,SWP_SHOWWINDOW,WS_CHILD,WS_POPUP},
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
        if SetWindowPos(hwnd.0, HWND_TOP, rect.left, rect.top, width, height, SWP_FRAMECHANGED | SWP_SHOWWINDOW) == 0 {
            return Err("Windows could not restore the panel window".into());
        }
    }
    Ok(())
}

fn show_panel(app: &tauri::AppHandle) {
    #[cfg(windows)] let window = panel_window(app);
    #[cfg(not(windows))] let window = app.get_webview_window("main");
    if let Some(window) = window {
        #[cfg(windows)]
        if !PANEL_PINNED.load(Ordering::Acquire) { let _ = place_popup(&window, None); }
        let _ = window.show();
        let _ = window.set_focus();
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
            position.y - height - 8
        } else {
            position.y + size.height as i32 + 8
        };
        (x, y)
    } else {
        (right - width - 8, bottom - height - 8)
    };
    x = x.clamp(left, (right - width).max(left));
    y = y.clamp(top, (bottom - height).max(top));
    window.set_position(PhysicalPosition::new(x, y)).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(windows)]
fn remove_window_chrome(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
        WS_CAPTION, WS_CHILD, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
        WS_THICKFRAME,
    };
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    unsafe {
        let mut style = GetWindowLongPtrW(hwnd.0, GWL_STYLE) as u32;
        style &= !(WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU);
        if style & WS_CHILD == 0 { style |= WS_POPUP; }
        SetWindowLongPtrW(hwnd.0, GWL_STYLE, style as isize);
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
    }
    Ok(())
}

#[cfg(windows)]
fn toggle_tray_popup(app: &tauri::AppHandle, rect: tauri::Rect) {
    suppress_popup_dismissal();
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
fn suppress_popup_dismissal() {
    SUPPRESS_POPUP_DISMISS.store(true, Ordering::Release);
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        SUPPRESS_POPUP_DISMISS.store(false, Ordering::Release);
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![system_probe, set_master_volume, set_master_mute, media_key, control_media, set_pin_mode, set_panel_size, set_popup_dialog, hide_popup, open_recycle_bin, empty_recycle_bin])
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "Show Dashlet", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            TrayIconBuilder::new()
                .icon(tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))?)
                .menu(&menu)
                .tooltip("Dashlet")
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_panel(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = event {
                        #[cfg(windows)] toggle_tray_popup(tray.app_handle(), rect);
                        #[cfg(not(windows))] toggle_panel(tray.app_handle());
                    }
                })
                .build(app)?;
            #[cfg(windows)] {
                if let Some(window) = app.get_webview_window("main") {
                    window.set_decorations(false)?;
                    window.set_shadow(false)?;
                    let _ = place_popup(&window, None);
                }
                let app_handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    if !DESKTOP_PINNED.load(Ordering::Acquire) { continue; }
                    if let Some(window) = panel_window(&app_handle) {
                        if ensure_desktop_attachment(&window).is_err() {
                            let hwnd_valid = window.hwnd().map(|hwnd| unsafe {
                                windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd.0) != 0
                            }).unwrap_or(false);
                            if !hwnd_valid { let _ = recreate_desktop_panel(&app_handle); }
                        }
                    } else {
                        let _ = recreate_desktop_panel(&app_handle);
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(windows)]
            if matches!(event, tauri::WindowEvent::Focused(false))
                && !PANEL_PINNED.load(Ordering::Acquire)
                && !PANEL_DIALOG_OPEN.load(Ordering::Acquire)
            {
                let window = window.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    if !SUPPRESS_POPUP_DISMISS.load(Ordering::Acquire)
                        && !PANEL_DIALOG_OPEN.load(Ordering::Acquire)
                    { let _ = window.hide(); }
                });
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Dashlet");
}
