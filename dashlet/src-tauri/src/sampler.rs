use super::{AudioStatus, BinStatus, Drive, MediaStatus, Probe, UserSettings};
use std::{
    collections::VecDeque,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};
use sysinfo::{Disks, System};
use tauri::Emitter;
#[cfg(not(windows))]
use tauri::Manager;

const CPU: u8 = 1;
const MEMORY: u8 = 2;
const DRIVES: u8 = 4;
const CONTROLS: u8 = 8;
static INTEREST: AtomicU8 = AtomicU8::new(15);
static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);
static FORCE_CONTROLS: AtomicBool = AtomicBool::new(false);
static SNAPSHOT: OnceLock<Mutex<Option<Probe>>> = OnceLock::new();
static OUTPUT_DEVICE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn interest(settings: &UserSettings) -> u8 {
    [
        ("cpu", CPU),
        ("memory", MEMORY),
        ("drives", DRIVES),
        ("controls", CONTROLS),
    ]
    .into_iter()
    .filter(|(name, _)| !settings.hidden.iter().any(|hidden| hidden == name))
    .fold(0, |mask, (_, bit)| mask | bit)
}

pub(super) fn configure(settings: &UserSettings) {
    INTEREST.store(interest(settings), Ordering::Release);
    let selected = OUTPUT_DEVICE.get_or_init(|| Mutex::new(None));
    if let Ok(mut value) = selected.lock() { *value = settings.output_device.clone(); }
}
pub(super) fn settings_open(open: bool) {
    SETTINGS_OPEN.store(open, Ordering::Release);
}
pub(super) fn request_controls() {
    FORCE_CONTROLS.store(true, Ordering::Release);
}
pub(super) fn snapshot() -> Option<Probe> {
    SNAPSHOT.get()?.lock().ok()?.clone()
}

fn due(now: Instant, last: Option<Instant>, interval: Duration) -> bool {
    last.is_none_or(|last| now.saturating_duration_since(last) >= interval)
}

fn record_cpu(history: &mut VecDeque<(u64, f32)>, now_ms: u64, value: f32) {
    history.push_back((
        now_ms,
        if value.is_finite() {
            value.clamp(0.0, 100.0)
        } else {
            0.0
        },
    ));
    while history
        .front()
        .is_some_and(|(at, _)| now_ms.saturating_sub(*at) >= 60_000)
        || history.len() > 60
    {
        history.pop_front();
    }
}

pub(super) fn start(app: tauri::AppHandle, settings: &UserSettings) {
    configure(settings);
    let output_device = settings.output_device.clone();
    SNAPSHOT.get_or_init(|| Mutex::new(None));
    std::thread::spawn(move || {
        // System::new_all scans processes which this dashboard never displays.
        // Keep the sampler on its own thread so shell/WinRT queries cannot block input.
        let mut system = System::new();
        let started = Instant::now();
        let mut history = VecDeque::with_capacity(60);
        let mut drives_at = None;
        let mut media_at = None;
        let mut audio_at = None;
        let mut bin_at = None;
        let mut watchers = None;
        let mut watchers_at = None;
        let mut previous_interest = 0;
        let mut was_visible = false;
        let mut last_emitted: Option<Probe> = None;
        let mut probe = Probe {
            cpu_percent: 0.0,
            cpu_history: Vec::new(),
            memory_used: 0,
            memory_total: 0,
            drives: Vec::new(),
            media: MediaStatus {
                available: false,
                title: String::new(),
                artist: String::new(),
                source: String::new(),
                message: "Checking media…".into(),
            },
            audio: AudioStatus {
                volume: 0.0,
                muted: false,
                available: false,
                device_id: output_device.clone(),
                message: "Checking audio…".into(),
            },
            recycle_bin: BinStatus {
                available: false,
                items: 0,
                bytes: 0,
                message: "Checking recycle bin…".into(),
            },
        };
        loop {
            let tick = Instant::now();
            #[cfg(windows)]
            let window = super::panel_window(&app);
            #[cfg(not(windows))]
            let window = app.get_webview_window("main");
            let visible = window
                .as_ref()
                .is_some_and(|window| window.is_visible().unwrap_or(false));
            let mask = INTEREST.load(Ordering::Acquire);
            let enabled = mask & !previous_interest;
            if enabled & DRIVES != 0 {
                drives_at = None;
            }
            if enabled & CONTROLS != 0 {
                media_at = None;
                audio_at = None;
                bin_at = None;
            }
            previous_interest = mask;
            if mask & CPU != 0 {
                system.refresh_cpu_usage();
                probe.cpu_percent = system.global_cpu_usage();
                record_cpu(
                    &mut history,
                    started.elapsed().as_millis() as u64,
                    probe.cpu_percent,
                );
                probe.cpu_history = history.iter().map(|(_, value)| *value).collect();
            }
            if visible {
                if mask & MEMORY != 0 {
                    system.refresh_memory();
                    probe.memory_used = system.used_memory();
                    probe.memory_total = system.total_memory();
                }
                if (mask & DRIVES != 0 || SETTINGS_OPEN.load(Ordering::Acquire))
                    && due(tick, drives_at, Duration::from_secs(15))
                {
                    let disks = Disks::new_with_refreshed_list();
                    probe.drives = disks
                        .list()
                        .iter()
                        .map(|disk| Drive {
                            name: format!(
                                "{} ({})",
                                disk.mount_point().display(),
                                disk.name().to_string_lossy()
                            ),
                            total: disk.total_space(),
                            available: disk.available_space(),
                        })
                        .collect();
                    drives_at = Some(tick);
                }
                if mask & CONTROLS != 0 {
                    let watchers =
                        watchers.get_or_insert_with(super::integration_events::Watchers::new);
                    if due(tick, watchers_at, Duration::from_secs(15)) {
                        watchers.retry();
                        watchers_at = Some(tick);
                    }
                    let media_changed = watchers.media_changed();
                    let audio_changed = watchers.audio_changed();
                    let force = FORCE_CONTROLS.swap(false, Ordering::AcqRel);
                    if force
                        || media_changed
                        || due(
                            tick,
                            media_at,
                            Duration::from_secs(watchers.media_interval()),
                        )
                    {
                        probe.media = super::current_media();
                        media_at = Some(tick);
                    }
                    if force
                        || audio_changed
                        || due(
                            tick,
                            audio_at,
                            Duration::from_secs(watchers.audio_interval()),
                        )
                    {
                        let selected = OUTPUT_DEVICE.get().and_then(|value| value.lock().ok().and_then(|value| value.clone()));
                        probe.audio = super::audio::status(selected.as_deref());
                        audio_at = Some(tick);
                    }
                    if force || due(tick, bin_at, Duration::from_secs(15)) {
                        probe.recycle_bin = super::bin_status();
                        bin_at = Some(tick);
                    }
                }
            }
            if let Ok(mut cached) = SNAPSHOT.get().unwrap().lock() {
                *cached = Some(probe.clone());
            }
            if visible && (!was_visible || last_emitted.as_ref() != Some(&probe)) {
                if let Some(window) = &window {
                    let _ = window.emit("system-probe", &probe);
                }
                last_emitted = Some(probe.clone());
            }
            was_visible = visible;
            // Hidden panels receive no rendering events; only the enabled CPU
            // history stays warm for an immediate, bounded history on reopening.
            std::thread::sleep(Duration::from_secs(1).saturating_sub(tick.elapsed()));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_is_bounded_and_expires_across_suspend() {
        let mut history = VecDeque::new();
        for second in 0..120 {
            record_cpu(&mut history, second * 1000, 10.0);
        }
        assert_eq!(history.len(), 60);
        assert_eq!(history.front().unwrap().0, 60_000);
        record_cpu(&mut history, 900_000, 20.0);
        assert_eq!(history.len(), 1);
    }
    #[test]
    fn disabled_sections_remove_native_interest() {
        let mut settings = UserSettings::default();
        settings.hidden = vec!["cpu".into(), "controls".into()];
        assert_eq!(interest(&settings), MEMORY | DRIVES);
        settings.hidden = settings.sections.clone();
        assert_eq!(interest(&settings), 0);
    }
    #[test]
    fn disk_cache_expires_at_fifteen_seconds() {
        let now = Instant::now();
        let interval = Duration::from_secs(15);
        assert!(due(now, None, interval));
        assert!(!due(now + Duration::from_secs(14), Some(now), interval));
        assert!(due(now + interval, Some(now), interval));
    }
}
