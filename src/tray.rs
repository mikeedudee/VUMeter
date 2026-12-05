use core::fmt::write;
use core::mem::{size_of, zeroed};

use windows_sys::Win32::Foundation::{BOOL, FALSE, HWND};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

use crate::config::{StackWideWriter, TRAY_ICON_ID, WM_APP_TRAY_ICON};
use crate::profile::ActiveProfile;

pub fn AddTrayIcon(hwnd: HWND, h_icon: HICON, profile: &ActiveProfile) -> bool {
    if hwnd.is_null() {
        return false;
    }

    let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
    nid.cbSize           = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd             = hwnd;
    nid.uID              = TRAY_ICON_ID;
    nid.uFlags           = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_APP_TRAY_ICON;
    nid.hIcon            = h_icon;

    let mut writer: StackWideWriter = StackWideWriter::New(&mut nid.szTip);
    if profile.is_custom {
        let _ = write(&mut writer, format_args!("VUMeter ["));
        writer.PushWideSlice(&profile.name_wide);
        let _ = write(&mut writer, format_args!("] (L-Click: Show/Hide, R-Click: Menu)"));
    } else {
        let _ = write(&mut writer, format_args!("VUMeter (Left-Click: Show/Hide, Right-Click: Menu)"));
    }

    let ok: BOOL = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
    ok != FALSE
}

pub fn NotifyTrayClickThrough(hwnd: HWND, hotkey_label: &str, profile: &ActiveProfile) {
    if hwnd.is_null() {
        return;
    }

    let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
    nid.cbSize      = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd        = hwnd;
    nid.uID         = TRAY_ICON_ID;
    nid.uFlags      = NIF_INFO;
    nid.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;

    let mut title_writer: StackWideWriter = StackWideWriter::New(&mut nid.szInfoTitle);
    if profile.is_custom {
        let _ = write(&mut title_writer, format_args!("VUMeter ["));
        title_writer.PushWideSlice(&profile.name_wide);
        let _ = write(&mut title_writer, format_args!("] Click-Through"));
    } else {
        let _ = write(&mut title_writer, format_args!("VUMeter Click-Through Enabled"));
    }

    let mut info_writer: StackWideWriter = StackWideWriter::New(&mut nid.szInfo);
    let _                                = write(
        &mut info_writer,
        format_args!("Press {} or right-click the tray icon to unlock.", hotkey_label),
    );

    let _ok: BOOL = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
}

pub fn RemoveTrayIcon(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }

    let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd   = hwnd;
    nid.uID    = TRAY_ICON_ID;

    let _ok: BOOL = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
}