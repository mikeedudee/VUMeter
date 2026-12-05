use core::fmt::write;
use core::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

use crate::config::StackWideWriter;
use crate::profile::ActiveProfile;

const EXE_PATH_CAP: usize = 300;
const RUN_CMD_CAP:  usize = 360;
const VAL_NAME_CAP: usize = 64;

fn WideStrLen(buf: &[u16]) -> usize {
    let mut len: usize = 0;
    while len < buf.len() && buf[len] != 0 {
        len += 1;
    }
    len
}

fn ToLowerAscii(ch: u16) -> u16 {
    if ch >= (b'A' as u16) && ch <= (b'Z' as u16) {
        ch + 32
    } else {
        ch
    }
}

fn WideStringsEqualIgnoreCase(a: &[u16], b: &[u16]) -> bool {
    let limit: usize = a.len().min(b.len());
    for idx in 0..limit {
        let ca: u16 = ToLowerAscii(a[idx]);
        let cb: u16 = ToLowerAscii(b[idx]);
        if ca != cb {
            return false;
        }
        if ca == 0 {
            return true;
        }
    }
    true
}

fn BuildRunValueName(profile: &ActiveProfile, out_buf: &mut [u16; VAL_NAME_CAP]) {
    let mut writer: StackWideWriter = StackWideWriter::New(out_buf);
    if profile.is_custom {
        let _ = write(&mut writer, format_args!("VUMeterRS_"));
        writer.PushWideSlice(&profile.name_wide);
    } else {
        let _ = write(&mut writer, format_args!("VUMeterRS"));
    }
}

fn BuildStartupCommand(profile: &ActiveProfile, out_buf: &mut [u16; RUN_CMD_CAP]) -> Option<usize> {
    let mut raw_buf: [u16; EXE_PATH_CAP] = [0u16; EXE_PATH_CAP];
    let     raw_len: usize               = unsafe {
        GetModuleFileNameW(null_mut(), raw_buf.as_mut_ptr(), (EXE_PATH_CAP - 2) as u32) as usize
    };
    if raw_len == 0 || raw_len >= EXE_PATH_CAP - 2 {
        return None;
    }
    raw_buf[raw_len] = 0;

    let mut writer: StackWideWriter = StackWideWriter::New(out_buf);
    let _                           = write(&mut writer, format_args!("\""));
    writer.PushWideSlice(&raw_buf);
    let _                           = write(&mut writer, format_args!("\""));

    if profile.is_custom {
        let _ = write(&mut writer, format_args!(" --profile "));
        writer.PushWideSlice(&profile.name_wide);
    }

    let unit_len: usize = WideStrLen(out_buf);
    if unit_len < 3 {
        return None;
    }
    Some(unit_len)
}

pub fn IsStartWithWindowsEnabled(profile: &ActiveProfile) -> bool {
    let mut expected_buf: [u16; RUN_CMD_CAP] = [0u16; RUN_CMD_CAP];
    if BuildStartupCommand(profile, &mut expected_buf).is_none() {
        return false;
    }

    let mut h_key:    HKEY = null_mut();
    let     open_res: u32  = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide_ptr!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_QUERY_VALUE,
            &mut h_key,
        )
    };
    if open_res != ERROR_SUCCESS || h_key.is_null() {
        return false;
    }

    let mut val_name:   [u16; VAL_NAME_CAP] = [0u16; VAL_NAME_CAP];
    let mut stored_buf: [u16; RUN_CMD_CAP]  = [0u16; RUN_CMD_CAP];
    BuildRunValueName(profile, &mut val_name);

    let mut reg_type: u32 = 0;
    let mut byte_len: u32 = ((RUN_CMD_CAP - 1) * 2) as u32;
    let     q_res:    u32 = unsafe {
        RegQueryValueExW(
            h_key,
            val_name.as_ptr(),
            null(),
            &mut reg_type,
            stored_buf.as_mut_ptr().cast::<u8>(),
            &mut byte_len,
        )
    };
    unsafe { let _ = RegCloseKey(h_key); }

    if q_res != ERROR_SUCCESS || reg_type != REG_SZ || byte_len < 4 {
        return false;
    }

    let max_units: usize  = ((byte_len as usize) / 2).min(RUN_CMD_CAP - 1);
    stored_buf[max_units] = 0;

    WideStringsEqualIgnoreCase(&stored_buf, &expected_buf)
}

pub fn SetStartWithWindows(profile: &ActiveProfile, enable: bool) -> bool {
    let mut h_key:    HKEY = null_mut();
    let     open_res: u32  = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide_ptr!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_SET_VALUE,
            &mut h_key,
        )
    };
    if open_res != ERROR_SUCCESS || h_key.is_null() {
        return false;
    }

    let mut val_name: [u16; VAL_NAME_CAP] = [0u16; VAL_NAME_CAP];
    BuildRunValueName(profile, &mut val_name);

    let ok: bool = if enable {
        let mut cmd_buf: [u16; RUN_CMD_CAP] = [0u16; RUN_CMD_CAP];
        if let Some(unit_len) = BuildStartupCommand(profile, &mut cmd_buf) {
            let byte_cnt: u32 = ((unit_len + 1) * 2) as u32;
            let set_res:  u32 = unsafe {
                RegSetValueExW(
                    h_key,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    cmd_buf.as_ptr().cast::<u8>(),
                    byte_cnt,
                )
            };
            set_res == ERROR_SUCCESS
        } else {
            false
        }
    } else {
        let del_res: u32 = unsafe { RegDeleteValueW(h_key, val_name.as_ptr()) };
        del_res == ERROR_SUCCESS
    };

    unsafe { let _ = RegCloseKey(h_key); }
    ok
}