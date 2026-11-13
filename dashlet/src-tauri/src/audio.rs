use serde::Serialize;

#[derive(Clone, PartialEq, Serialize)]
pub(crate) struct OutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, PartialEq, Serialize)]
pub(crate) struct MixerSession {
    pub id: String,
    pub name: String,
    pub process_id: u32,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Clone, PartialEq, Serialize)]
pub(crate) struct AudioStatus {
    pub volume: f32,
    pub muted: bool,
    pub available: bool,
    pub device_id: Option<String>,
    pub message: String,
}

#[cfg(windows)]
mod windows_audio {
    use super::{AudioStatus, MixerSession, OutputDevice};
    use windows::core::{Interface, PCWSTR, PWSTR};
    use windows::Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::Endpoints::IAudioEndpointVolume,
        Media::Audio::{
            eConsole, eRender, AudioSessionStateActive, IAudioSessionControl2,
            IAudioSessionEnumerator, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
            ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
            COINIT_MULTITHREADED, STGM_READ,
        },
        UI::Shell::PropertiesSystem::PSFormatForDisplayAlloc,
    };

    const E_ALREADY_INITIALIZED: i32 = 0x80010106u32 as i32;

    pub(crate) fn with_com<T>(
        f: impl FnOnce() -> windows::core::Result<T>,
    ) -> windows::core::Result<T> {
        unsafe {
            let init = CoInitializeEx(None, COINIT_MULTITHREADED);
            let already_initialized = init.0 == E_ALREADY_INITIALIZED;
            if init.is_err() && !already_initialized {
                return Err(windows::core::Error::from_hresult(init));
            }
            let result = f();
            if !already_initialized {
                CoUninitialize();
            }
            result
        }
    }

    fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
    }

    fn owned_string(value: PWSTR) -> String {
        let result = unsafe { value.to_string() }.unwrap_or_default();
        unsafe {
            CoTaskMemFree(Some(value.0 as _));
        }
        result
    }

    fn device_id(device: &IMMDevice) -> windows::core::Result<String> {
        unsafe { Ok(owned_string(device.GetId()?)) }
    }

    fn device_name(device: &IMMDevice) -> String {
        let result = unsafe {
            device
                .OpenPropertyStore(STGM_READ)
                .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
                .and_then(|value| {
                    PSFormatForDisplayAlloc(&PKEY_Device_FriendlyName, &value, Default::default())
                })
                .map(owned_string)
        };
        result.unwrap_or_else(|_| "Unnamed output device".into())
    }

    fn endpoint(
        enumerator: &IMMDeviceEnumerator,
        selected: Option<&str>,
    ) -> windows::core::Result<(IMMDevice, String)> {
        let (device, id) = match selected.filter(|id| !id.is_empty()) {
            Some(id) => {
                let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
                let device = unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr()))? };
                (device, id.to_owned())
            }
            None => {
                let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole)? };
                let id = device_id(&device)?;
                (device, id)
            }
        };
        Ok((device, id))
    }

    fn activate_volume(device: &IMMDevice) -> windows::core::Result<IAudioEndpointVolume> {
        unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
    }

    pub(crate) fn status(selected: Option<&str>) -> AudioStatus {
        let result = with_com(|| {
            let enumerator = enumerator()?;
            let (device, id) = endpoint(&enumerator, selected)?;
            let volume = activate_volume(&device)?;
            unsafe {
                Ok(AudioStatus {
                    volume: volume.GetMasterVolumeLevelScalar()?,
                    muted: volume.GetMute()?.as_bool(),
                    available: true,
                    device_id: Some(id),
                    message: device_name(&device),
                })
            }
        });
        result.unwrap_or_else(|error| AudioStatus {
            volume: 0.0,
            muted: false,
            available: false,
            device_id: selected.map(str::to_owned),
            message: format!("Audio unavailable: {error}"),
        })
    }

    pub(crate) fn devices() -> windows::core::Result<Vec<OutputDevice>> {
        with_com(|| {
            let enumerator = enumerator()?;
            let default_id =
                unsafe { device_id(&enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?)? };
            let collection =
                unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)? };
            let count = unsafe { collection.GetCount()? };
            let mut devices = Vec::with_capacity(count as usize);
            for index in 0..count {
                let device = unsafe { collection.Item(index)? };
                let id = device_id(&device)?;
                devices.push(OutputDevice {
                    is_default: id == default_id,
                    name: device_name(&device),
                    id,
                });
            }
            Ok(devices)
        })
    }

    fn session_name(control: &IAudioSessionControl2, process_id: u32) -> String {
        let name = unsafe { control.GetDisplayName().ok().map(owned_string) }.unwrap_or_default();
        if name.trim().is_empty() {
            if process_id == 0 {
                "System sounds".into()
            } else {
                format!("Process {process_id}")
            }
        } else {
            name
        }
    }

    fn session_volume(
        control: &IAudioSessionControl2,
    ) -> windows::core::Result<ISimpleAudioVolume> {
        control.cast()
    }

    fn sessions_for_device(device: &IMMDevice) -> windows::core::Result<Vec<MixerSession>> {
        let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None)? };
        let enumerator: IAudioSessionEnumerator = unsafe { manager.GetSessionEnumerator()? };
        let count = unsafe { enumerator.GetCount()? };
        let mut sessions = Vec::new();
        for index in 0..count {
            let control = unsafe { enumerator.GetSession(index)? };
            let control: IAudioSessionControl2 = control.cast()?;
            let state = unsafe { control.GetState()? };
            if state != AudioSessionStateActive {
                continue;
            }
            if unsafe { control.IsSystemSoundsSession() == windows::core::HRESULT(0) } {
                continue;
            }
            let process_id = unsafe { control.GetProcessId()? };
            let id = unsafe { owned_string(control.GetSessionInstanceIdentifier()?) };
            let volume = session_volume(&control)?;
            sessions.push(MixerSession {
                id,
                name: session_name(&control, process_id),
                process_id,
                volume: unsafe { volume.GetMasterVolume()? },
                muted: unsafe { volume.GetMute()?.as_bool() },
            });
        }
        Ok(sessions)
    }

    pub(crate) fn sessions(selected: Option<&str>) -> windows::core::Result<Vec<MixerSession>> {
        with_com(|| {
            let enumerator = enumerator()?;
            let (device, _) = endpoint(&enumerator, selected)?;
            sessions_for_device(&device)
        })
    }

    fn set_session_value(
        selected: Option<&str>,
        session_id: &str,
        action: impl FnOnce(&ISimpleAudioVolume) -> windows::core::Result<()>,
    ) -> windows::core::Result<()> {
        with_com(|| {
            let enumerator = enumerator()?;
            let (device, _) = endpoint(&enumerator, selected)?;
            let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None)? };
            let session_enumerator = unsafe { manager.GetSessionEnumerator()? };
            let count = unsafe { session_enumerator.GetCount()? };
            for index in 0..count {
                let control = unsafe { session_enumerator.GetSession(index)? };
                let control: IAudioSessionControl2 = control.cast()?;
                let id = unsafe { owned_string(control.GetSessionInstanceIdentifier()?) };
                if id == session_id {
                    return action(&session_volume(&control)?);
                }
            }
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070490u32 as i32,
            )))
        })
    }

    pub(crate) fn set_volume(selected: Option<&str>, volume: f32) -> windows::core::Result<()> {
        with_com(|| {
            let enumerator = enumerator()?;
            let (device, _) = endpoint(&enumerator, selected)?;
            unsafe {
                activate_volume(&device)?
                    .SetMasterVolumeLevelScalar(volume.clamp(0.0, 1.0), std::ptr::null())
            }
        })
    }

    pub(crate) fn set_mute(selected: Option<&str>, muted: bool) -> windows::core::Result<()> {
        with_com(|| {
            let enumerator = enumerator()?;
            let (device, _) = endpoint(&enumerator, selected)?;
            unsafe { activate_volume(&device)?.SetMute(muted, std::ptr::null()) }
        })
    }

    pub(crate) fn set_session_volume(
        selected: Option<&str>,
        session_id: &str,
        volume: f32,
    ) -> windows::core::Result<()> {
        set_session_value(selected, session_id, |volume_control| unsafe {
            volume_control.SetMasterVolume(volume.clamp(0.0, 1.0), std::ptr::null())
        })
    }

    pub(crate) fn set_session_mute(
        selected: Option<&str>,
        session_id: &str,
        muted: bool,
    ) -> windows::core::Result<()> {
        set_session_value(selected, session_id, |volume_control| unsafe {
            volume_control.SetMute(muted, std::ptr::null())
        })
    }
}

#[cfg(windows)]
pub(crate) use windows_audio::{
    devices, sessions, set_mute, set_session_mute, set_session_volume, set_volume, status,
};

#[cfg(not(windows))]
pub(crate) fn status(selected: Option<&str>) -> AudioStatus {
    AudioStatus {
        volume: 0.0,
        muted: false,
        available: false,
        device_id: selected.map(str::to_owned),
        message: "Audio output selection is supported on Windows only".into(),
    }
}

#[cfg(not(windows))]
pub(crate) fn devices() -> Result<Vec<OutputDevice>, String> {
    Err("Audio output selection is supported on Windows only".into())
}

#[cfg(not(windows))]
pub(crate) fn sessions(_selected: Option<&str>) -> Result<Vec<MixerSession>, String> {
    Err("Per-app audio mixing is supported on Windows only".into())
}

#[cfg(not(windows))]
pub(crate) fn set_volume(_selected: Option<&str>, _volume: f32) -> Result<(), String> {
    Err("Audio output selection is supported on Windows only".into())
}

#[cfg(not(windows))]
pub(crate) fn set_mute(_selected: Option<&str>, _muted: bool) -> Result<(), String> {
    Err("Audio output selection is supported on Windows only".into())
}

#[cfg(not(windows))]
pub(crate) fn set_session_volume(
    _selected: Option<&str>,
    _session_id: &str,
    _volume: f32,
) -> Result<(), String> {
    Err("Per-app audio mixing is supported on Windows only".into())
}

#[cfg(not(windows))]
pub(crate) fn set_session_mute(
    _selected: Option<&str>,
    _session_id: &str,
    _muted: bool,
) -> Result<(), String> {
    Err("Per-app audio mixing is supported on Windows only".into())
}
