//! Volume, network and Bluetooth changes, reported by Windows as they happen.

use std::{
    collections::HashMap,
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
};

use windows::{
    core::{implement, Result, HSTRING, PCWSTR},
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::{DeviceInformation, DeviceInformationUpdate, DeviceWatcher},
    },
    Foundation::TypedEventHandler,
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler},
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
};

#[derive(Debug, PartialEq)]
pub enum Signal {
    Volume { level: f32, muted: bool },
    Online(bool),
    Device { name: String, connected: bool },
}

/// Queues a signal and wakes the window.
#[derive(Clone)]
struct Report {
    sender: Sender<Signal>,
    notify: Arc<dyn Fn() + Send + Sync>,
}

impl Report {
    fn send(&self, signal: Signal) {
        if self.sender.send(signal).is_ok() {
            (self.notify)();
        }
    }
}

pub fn start(notify: impl Fn() + Send + Sync + 'static) -> Receiver<Signal> {
    let (sender, receiver) = channel();
    let report = Report { sender, notify: Arc::new(notify) };
    thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        // Each works without the others. The values must stay alive for the events to keep coming.
        let _network = watch_network(&report);
        let _classic = watch_devices(&report, BluetoothDevice::GetDeviceSelectorFromConnectionStatus);
        let _low_energy = watch_devices(&report, BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus);
        let _ = watch_volume(&report);
    });
    receiver
}

fn watch_network(report: &Report) -> Result<i64> {
    let report = report.clone();
    let last = Mutex::new(online());
    NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
        let now = online();
        // Windows reports several changes for each connection.
        if let Ok(mut last) = last.lock() {
            if *last != now {
                *last = now;
                report.send(Signal::Online(now));
            }
        }
        Ok(())
    }))
}

/// Fails when there is no connection at all.
fn online() -> bool {
    NetworkInformation::GetInternetConnectionProfile()
        .and_then(|profile| profile.GetNetworkConnectivityLevel())
        .is_ok_and(|level| level == NetworkConnectivityLevel::InternetAccess)
}

#[derive(Default)]
struct Devices {
    names: HashMap<HSTRING, String>,
    /// The devices found first were already connected.
    listed: bool,
}

fn watch_devices(report: &Report, selector: fn(BluetoothConnectionStatus) -> Result<HSTRING>) -> Result<DeviceWatcher> {
    let query = selector(BluetoothConnectionStatus::Connected)?;
    let watcher = DeviceInformation::CreateWatcherAqsFilter(&query)?;
    let devices = Arc::new(Mutex::new(Devices::default()));

    let (known, to) = (devices.clone(), report.clone());
    watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, device| {
        if let (Some(device), Ok(mut known)) = (device.as_ref(), known.lock()) {
            let name = device.Name()?.to_string();
            known.names.insert(device.Id()?, name.clone());
            if known.listed && !name.is_empty() {
                to.send(Signal::Device { name, connected: true });
            }
        }
        Ok(())
    }))?;
    let (known, to) = (devices.clone(), report.clone());
    watcher.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, device| {
        if let (Some(device), Ok(mut known)) = (device.as_ref(), known.lock()) {
            if let Some(name) = known.names.remove(&device.Id()?).filter(|name| !name.is_empty()) {
                to.send(Signal::Device { name, connected: false });
            }
        }
        Ok(())
    }))?;
    // Windows sends nothing after the first list unless this one is handled too.
    watcher.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(|_, _| Ok(())))?;
    watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
        if let Ok(mut known) = devices.lock() {
            known.listed = true;
        }
        Ok(())
    }))?;
    watcher.Start()?;
    Ok(watcher)
}

/// Follows the default speakers for as long as the app runs.
fn watch_volume(report: &Report) -> Result<()> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let (changed, changes) = channel();
        let on_change: IMMNotificationClient = DefaultDevice(changed).into();
        devices.RegisterEndpointNotificationCallback(&on_change)?;
        let on_volume: IAudioEndpointVolumeCallback = Volume(report.clone()).into();
        loop {
            // There may be no speakers right now.
            let speakers = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .and_then(|device| device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None));
            if let Ok(speakers) = &speakers {
                speakers.RegisterControlChangeNotify(&on_volume)?;
            }
            let stopped = changes.recv().is_err();
            if let Ok(speakers) = &speakers {
                let _ = speakers.UnregisterControlChangeNotify(&on_volume);
            }
            if stopped {
                return Ok(());
            }
        }
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct Volume(Report);

impl IAudioEndpointVolumeCallback_Impl for Volume_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(data) = unsafe { data.as_ref() } {
            self.0.send(Signal::Volume { level: data.fMasterVolume, muted: data.bMuted.as_bool() });
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DefaultDevice(Sender<()>);

impl IMMNotificationClient_Impl for DefaultDevice_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            let _ = self.0.send(());
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
