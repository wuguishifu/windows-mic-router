//! Notices when apps start using audio, or devices come and go.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    DEVICE_STATE, EDataFlow, ERole, IAudioSessionControl, IAudioSessionManager2,
    IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::{PCWSTR, Ref, Result, implement};

use crate::com;
use crate::devices::{Flow, active_devices};

/// Apps open several streams at once when they start. Waiting a little handles them together, and
/// gives Windows time to know the app.
const SETTLE: Duration = Duration::from_millis(300);
/// How often to check anyway, in case a notification is missed.
const RECHECK: Duration = Duration::from_secs(15);

enum Message {
    AudioChanged,
    DevicesChanged,
    Stop,
}

/// Calls back on its own thread when audio use may have changed, until it's dropped.
pub struct Watcher {
    messages: Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Calls `on_change` once right away, then after every change.
    pub fn start(on_change: impl FnMut() + Send + 'static) -> Result<Self> {
        com::init()?;
        let (messages, received) = mpsc::channel();
        let sender = messages.clone();
        let thread = thread::spawn(move || run(&sender, &received, on_change));
        Ok(Self {
            messages,
            thread: Some(thread),
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.messages.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(sender: &Sender<Message>, received: &Receiver<Message>, mut on_change: impl FnMut()) {
    // Without notifications, the regular recheck still works.
    let _devices = DeviceListener::register(sender);
    let mut sessions = SessionListeners::register(sender);
    on_change();
    loop {
        let mut devices_changed = false;
        match received.recv_timeout(RECHECK) {
            Ok(Message::AudioChanged) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Message::DevicesChanged) => devices_changed = true,
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
        }
        thread::sleep(SETTLE);
        for message in received.try_iter() {
            match message {
                Message::AudioChanged => {}
                Message::DevicesChanged => devices_changed = true,
                Message::Stop => return,
            }
        }
        if devices_changed {
            // Listeners are per device. The old ones go first.
            drop(sessions);
            sessions = SessionListeners::register(sender);
        }
        on_change();
    }
}

/// Listens for devices coming and going.
struct DeviceListener {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl DeviceListener {
    fn register(sender: &Sender<Message>) -> Result<Self> {
        let enumerator = com::device_enumerator()?;
        let client: IMMNotificationClient = DeviceNotifications(sender.clone()).into();
        // SAFETY: the client is kept until it's unregistered.
        unsafe { enumerator.RegisterEndpointNotificationCallback(&client)? };
        Ok(Self { enumerator, client })
    }
}

impl Drop for DeviceListener {
    fn drop(&mut self) {
        // SAFETY: it was registered with this enumerator.
        let _ = unsafe {
            self.enumerator
                .UnregisterEndpointNotificationCallback(&self.client)
        };
    }
}

/// Listens for new sessions on every connected device.
struct SessionListeners(Vec<(IAudioSessionManager2, IAudioSessionNotification)>);

impl SessionListeners {
    fn register(sender: &Sender<Message>) -> Self {
        let devices = com::device_enumerator().map(|enumerator| {
            Flow::ALL
                .into_iter()
                .filter_map(|flow| active_devices(&enumerator, flow).ok())
                .flatten()
                .collect::<Vec<_>>()
        });
        Self(
            devices
                .unwrap_or_default()
                .iter()
                .filter_map(|device| Self::register_device(device, sender).ok())
                .collect(),
        )
    }

    fn register_device(
        device: &IMMDevice,
        sender: &Sender<Message>,
    ) -> Result<(IAudioSessionManager2, IAudioSessionNotification)> {
        let listener: IAudioSessionNotification = SessionNotifications(sender.clone()).into();
        // SAFETY: the manager and listener are kept until the listener is unregistered.
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            manager.RegisterSessionNotification(&listener)?;
            // Windows only starts notifying once the sessions have been counted.
            manager.GetSessionEnumerator()?.GetCount()?;
            Ok((manager, listener))
        }
    }
}

impl Drop for SessionListeners {
    fn drop(&mut self) {
        for (manager, listener) in &self.0 {
            // SAFETY: it was registered with this manager.
            let _ = unsafe { manager.UnregisterSessionNotification(listener) };
        }
    }
}

// Windows makes these calls on its own threads, and they mustn't block it, so they only send.

#[implement(IAudioSessionNotification)]
struct SessionNotifications(Sender<Message>);

impl IAudioSessionNotification_Impl for SessionNotifications_Impl {
    fn OnSessionCreated(&self, _session: Ref<'_, IAudioSessionControl>) -> Result<()> {
        let _ = self.0.send(Message::AudioChanged);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceNotifications(Sender<Message>);

impl IMMNotificationClient_Impl for DeviceNotifications_Impl {
    fn OnDeviceStateChanged(&self, _device: &PCWSTR, _state: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(Message::DevicesChanged);
        Ok(())
    }

    fn OnDeviceAdded(&self, _device: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Message::DevicesChanged);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _device: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Message::DevicesChanged);
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _device: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _device: &PCWSTR, _key: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
