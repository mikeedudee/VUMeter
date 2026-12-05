use core::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::core::{PCWSTR, Result as WinResult, implement};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::config::WM_APP_DEFAULT_DEVICE_CHANGED;

static WATCHER_TARGET_HWND:    AtomicIsize = AtomicIsize::new(0);
static DEFAULT_CHANGE_PENDING: AtomicBool  = AtomicBool::new(false);

pub struct DeviceWatcher {
    enumerator: Option<IMMDeviceEnumerator>,
    client:     Option<IMMNotificationClient>,
}

#[implement(IMMNotificationClient)]
struct AudioDeviceNotifier;

fn NotifyDefaultPlaybackChanged() {
    if !DEFAULT_CHANGE_PENDING.swap(true, Ordering::AcqRel) {
        let raw_hwnd: isize = WATCHER_TARGET_HWND.load(Ordering::Acquire);
        if raw_hwnd != 0 {
            let hwnd: HWND = raw_hwnd as HWND;
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_DEFAULT_DEVICE_CHANGED, 0, 0);
            }
        }
    }
}

impl IMMNotificationClient_Impl for AudioDeviceNotifier_Impl {
    fn OnDeviceStateChanged(&self, _pwstrdeviceid: &PCWSTR, _dwnewstate: DEVICE_STATE) -> WinResult<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> WinResult<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> WinResult<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow:                  EDataFlow,
        role:                  ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> WinResult<()> {
        if flow == eRender && role == eConsole {
            NotifyDefaultPlaybackChanged();
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _pwstrdeviceid: &PCWSTR, _key: &PROPERTYKEY) -> WinResult<()> {
        Ok(())
    }
}

pub fn InitDeviceWatcher() -> DeviceWatcher {
    DeviceWatcher {
        enumerator: None,
        client:     None,
    }
}

pub fn ClearDefaultDevicePending() {
    DEFAULT_CHANGE_PENDING.store(false, Ordering::Release);
}

pub fn StartDeviceWatcher(watcher: &mut DeviceWatcher, hwnd: HWND) -> bool {
    StopDeviceWatcher(watcher);

    WATCHER_TARGET_HWND.store(hwnd as isize, Ordering::Release);
    DEFAULT_CHANGE_PENDING.store(false, Ordering::Release);

    let enumerator: IMMDeviceEnumerator = match unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    } {
        Ok(e)  => e,
        Err(_) => return false,
    };

    let client: IMMNotificationClient = AudioDeviceNotifier.into();
    if unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }.is_err() {
        return false;
    }

    watcher.enumerator = Some(enumerator);
    watcher.client     = Some(client);
    true
}

pub fn StopDeviceWatcher(watcher: &mut DeviceWatcher) {
    WATCHER_TARGET_HWND.store(0, Ordering::Release);
    DEFAULT_CHANGE_PENDING.store(false, Ordering::Release);

    if let (Some(enumerator), Some(client)) = (watcher.enumerator.take(), watcher.client.take()) {
        let _ = unsafe { enumerator.UnregisterEndpointNotificationCallback(&client) };
    }
}