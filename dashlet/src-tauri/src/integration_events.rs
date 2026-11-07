//! Notification handlers only mark cached data dirty. Native reads stay on the sampler thread.
#[cfg(windows)]
mod platform {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::{
        Foundation::TypedEventHandler,
        Media::Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as MediaManager,
        },
        Win32::{
            Foundation::PROPERTYKEY,
            Media::Audio::{Endpoints::*, *},
            System::Com::*,
        },
        core::{PCWSTR, implement},
    };
    static MEDIA_DIRTY: AtomicBool = AtomicBool::new(true);
    static AUDIO_DIRTY: AtomicBool = AtomicBool::new(true);
    static DEVICE_DIRTY: AtomicBool = AtomicBool::new(true);

    #[implement(IAudioEndpointVolumeCallback)]
    struct VolumeChanged;
    impl IAudioEndpointVolumeCallback_Impl for VolumeChanged_Impl {
        fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
            AUDIO_DIRTY.store(true, Ordering::Release);
            Ok(())
        }
    }
    #[implement(IMMNotificationClient)]
    struct DevicesChanged;
    fn device_changed() -> windows::core::Result<()> {
        DEVICE_DIRTY.store(true, Ordering::Release);
        AUDIO_DIRTY.store(true, Ordering::Release);
        Ok(())
    }
    impl IMMNotificationClient_Impl for DevicesChanged_Impl {
        fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
            device_changed()
        }
        fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
            device_changed()
        }
        fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
            device_changed()
        }
        fn OnDefaultDeviceChanged(
            &self,
            _: EDataFlow,
            _: ERole,
            _: &PCWSTR,
        ) -> windows::core::Result<()> {
            device_changed()
        }
        fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
            device_changed()
        }
    }

    struct AudioWatch {
        enumerator: IMMDeviceEnumerator,
        devices: IMMNotificationClient,
        volume: IAudioEndpointVolumeCallback,
        endpoint: Option<IAudioEndpointVolume>,
    }
    impl AudioWatch {
        fn new() -> windows::core::Result<Self> {
            unsafe {
                let enumerator: IMMDeviceEnumerator = CoCreateInstance(
                    &windows::core::GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E),
                    None,
                    CLSCTX_ALL,
                )?;
                let devices: IMMNotificationClient = DevicesChanged.into();
                enumerator.RegisterEndpointNotificationCallback(&devices)?;
                let mut watch = Self {
                    enumerator,
                    devices,
                    volume: VolumeChanged.into(),
                    endpoint: None,
                };
                watch.bind_endpoint();
                Ok(watch)
            }
        }
        fn bind_endpoint(&mut self) {
            unsafe {
                if let Some(endpoint) = self.endpoint.take() {
                    let _ = endpoint.UnregisterControlChangeNotify(&self.volume);
                }
                let result = (|| {
                    let device = self.enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
                    let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
                    endpoint.RegisterControlChangeNotify(&self.volume)?;
                    Ok::<_, windows::core::Error>(endpoint)
                })();
                self.endpoint = result.ok();
                AUDIO_DIRTY.store(true, Ordering::Release);
            }
        }
    }
    impl Drop for AudioWatch {
        fn drop(&mut self) {
            unsafe {
                if let Some(endpoint) = self.endpoint.take() {
                    let _ = endpoint.UnregisterControlChangeNotify(&self.volume);
                }
                let _ = self
                    .enumerator
                    .UnregisterEndpointNotificationCallback(&self.devices);
            }
        }
    }

    struct MediaWatch {
        manager: MediaManager,
        current: Option<i64>,
        sessions: Option<i64>,
        session: Option<(Session, i64)>,
    }
    impl MediaWatch {
        fn new() -> windows::core::Result<Self> {
            let manager = pollster::block_on(async { MediaManager::RequestAsync()?.await })?;
            let mut watch = Self {
                manager,
                current: None,
                sessions: None,
                session: None,
            };
            watch.current = Some(
                watch
                    .manager
                    .CurrentSessionChanged(&TypedEventHandler::new(|_, _| {
                        MEDIA_DIRTY.store(true, Ordering::Release);
                        Ok(())
                    }))?,
            );
            watch.sessions = Some(watch.manager.SessionsChanged(&TypedEventHandler::new(
                |_, _| {
                    MEDIA_DIRTY.store(true, Ordering::Release);
                    Ok(())
                },
            ))?);
            watch.bind_session();
            Ok(watch)
        }
        fn bind_session(&mut self) {
            let next = self.manager.GetCurrentSession().ok();
            if self.session.as_ref().map(|(session, _)| session) == next.as_ref() {
                return;
            }
            if let Some((session, token)) = self.session.take() {
                let _ = session.RemoveMediaPropertiesChanged(token);
            }
            if let Some(session) = next {
                if let Ok(token) =
                    session.MediaPropertiesChanged(&TypedEventHandler::new(|_, _| {
                        MEDIA_DIRTY.store(true, Ordering::Release);
                        Ok(())
                    }))
                {
                    self.session = Some((session, token));
                }
            }
        }
    }
    impl Drop for MediaWatch {
        fn drop(&mut self) {
            if let Some((session, token)) = self.session.take() {
                let _ = session.RemoveMediaPropertiesChanged(token);
            }
            if let Some(token) = self.current {
                let _ = self.manager.RemoveCurrentSessionChanged(token);
            }
            if let Some(token) = self.sessions {
                let _ = self.manager.RemoveSessionsChanged(token);
            }
        }
    }

    pub(crate) struct Watchers {
        media: Option<MediaWatch>,
        audio: Option<AudioWatch>,
        com_initialized: bool,
    }
    impl Watchers {
        pub(crate) fn new() -> Self {
            let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let mut watchers = Self {
                media: None,
                audio: None,
                com_initialized: initialized,
            };
            watchers.retry();
            watchers
        }
        pub(crate) fn retry(&mut self) {
            if self.media.is_none() {
                self.media = MediaWatch::new().ok();
            } else if let Some(watch) = &mut self.media {
                watch.bind_session();
            }
            if self.audio.is_none() {
                self.audio = AudioWatch::new().ok();
            }
        }
        pub(crate) fn media_changed(&mut self) -> bool {
            let changed = MEDIA_DIRTY.swap(false, Ordering::AcqRel);
            if changed {
                if let Some(watch) = &mut self.media {
                    watch.bind_session();
                }
            }
            changed
        }
        pub(crate) fn audio_changed(&mut self) -> bool {
            if DEVICE_DIRTY.swap(false, Ordering::AcqRel) {
                if let Some(watch) = &mut self.audio {
                    watch.bind_endpoint();
                }
            }
            AUDIO_DIRTY.swap(false, Ordering::AcqRel)
        }
        pub(crate) fn media_interval(&self) -> u64 {
            if self.media.is_some() { 15 } else { 2 }
        }
        pub(crate) fn audio_interval(&self) -> u64 {
            if self.audio.is_some() { 15 } else { 1 }
        }
    }
    impl Drop for Watchers {
        fn drop(&mut self) {
            drop(self.media.take());
            drop(self.audio.take());
            if self.com_initialized {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }
}

#[cfg(windows)]
pub(crate) use platform::Watchers;

#[cfg(not(windows))]
pub(crate) struct Watchers;
#[cfg(not(windows))]
impl Watchers {
    pub(crate) fn new() -> Self {
        Self
    }
    pub(crate) fn retry(&mut self) {}
    pub(crate) fn media_changed(&mut self) -> bool {
        false
    }
    pub(crate) fn audio_changed(&mut self) -> bool {
        false
    }
    pub(crate) fn media_interval(&self) -> u64 {
        2
    }
    pub(crate) fn audio_interval(&self) -> u64 {
        1
    }
}
