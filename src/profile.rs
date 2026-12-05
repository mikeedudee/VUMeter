#![allow(dead_code)]

use core::fmt::write;
use core::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, TRUE,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, SW_SHOWNORMAL, WM_APP};

use crate::config::StackWideWriter;

pub const PROFILE_NAME_CAP:       usize = 32;
pub const PROFILE_CLASS_CAP:      usize = 64;
pub const IDLE_DIM_TIMER_ID:      usize = 2;
pub const IDLE_DIM_TIMEOUT_MS:    u32   = 10_000;
pub const WM_APP_WAKE_INSTANCE:   u32   = WM_APP + 20;

pub const CMD_TRIM_NEG12:         u32   = 3100;
pub const CMD_TRIM_NEG9:          u32   = 3101;
pub const CMD_TRIM_NEG6:          u32   = 3102;
pub const CMD_TRIM_NEG3:          u32   = 3103;
pub const CMD_TRIM_ZERO:          u32   = 3104;
pub const CMD_TRIM_POS3:          u32   = 3105;
pub const CMD_TRIM_POS6:          u32   = 3106;
pub const CMD_TRIM_POS9:          u32   = 3107;
pub const CMD_TRIM_POS12:         u32   = 3108;

pub const CMD_IDLE_DIM_TOGGLE:    u32   = 3120;

pub const CMD_PROFILE_LAUNCH_MIC:  u32  = 3130;
pub const CMD_PROFILE_LAUNCH_AUX1: u32  = 3131;
pub const CMD_PROFILE_LAUNCH_AUX2: u32  = 3132;
pub const CMD_PROFILE_LAUNCH_MSTR: u32  = 3133;

const MAX_CMDLINE_UNITS:          usize = 2048;
const MAX_PROFILE_CHARS:          usize = 24;
const EXE_PATH_CAP:               usize = 300;
const MUTEX_NAME_CAP:             usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TrimPreset {
    Neg12Db = 0,
    Neg9Db  = 1,
    Neg6Db  = 2,
    Neg3Db  = 3,
    ZeroDb  = 4,
    Pos3Db  = 5,
    Pos6Db  = 6,
    Pos9Db  = 7,
    Pos12Db = 8,
}

#[derive(Clone, Copy)]
pub struct ActiveProfile {
    pub name_wide: [u16; PROFILE_NAME_CAP],
    pub name_len:  usize,
    pub is_custom: bool,
}

pub struct ProfileInstanceGuard {
    pub mutex_handle: HANDLE,
}

pub fn TrimPresetFromIni(val: i32) -> TrimPreset {
    match val {
        0 => TrimPreset::Neg12Db,
        1 => TrimPreset::Neg9Db,
        2 => TrimPreset::Neg6Db,
        3 => TrimPreset::Neg3Db,
        5 => TrimPreset::Pos3Db,
        6 => TrimPreset::Pos6Db,
        7 => TrimPreset::Pos9Db,
        8 => TrimPreset::Pos12Db,
        _ => TrimPreset::ZeroDb,
    }
}

pub fn TrimGainLinear(preset: TrimPreset) -> f32 {
    match preset {
        TrimPreset::Neg12Db => 0.251_188_64,
        TrimPreset::Neg9Db  => 0.354_813_39,
        TrimPreset::Neg6Db  => 0.501_187_23,
        TrimPreset::Neg3Db  => 0.707_945_78,
        TrimPreset::ZeroDb  => 1.000_000_00,
        TrimPreset::Pos3Db  => 1.412_537_54,
        TrimPreset::Pos6Db  => 1.995_262_31,
        TrimPreset::Pos9Db  => 2.818_382_93,
        TrimPreset::Pos12Db => 3.981_071_71,
    }
}

pub fn TrimLabel(preset: TrimPreset) -> &'static str {
    match preset {
        TrimPreset::Neg12Db => "-12 dB",
        TrimPreset::Neg9Db  => "-9 dB",
        TrimPreset::Neg6Db  => "-6 dB",
        TrimPreset::Neg3Db  => "-3 dB",
        TrimPreset::ZeroDb  => "0 dB (Unity Bypass)",
        TrimPreset::Pos3Db  => "+3 dB",
        TrimPreset::Pos6Db  => "+6 dB",
        TrimPreset::Pos9Db  => "+9 dB",
        TrimPreset::Pos12Db => "+12 dB",
    }
}

fn IsAsciiSpace(ch: u16) -> bool {
    ch == (b' ' as u16) || ch == (b'\t' as u16)
}

fn IsProfileSafeChar(ch: u16) -> bool {
    (ch >= (b'A' as u16) && ch <= (b'Z' as u16))
        || (ch >= (b'a' as u16) && ch <= (b'z' as u16))
        || (ch >= (b'0' as u16) && ch <= (b'9' as u16))
        || ch == (b'_' as u16)
        || ch == (b'-' as u16)
}

fn ToLowerAscii(ch: u16) -> u16 {
    if ch >= (b'A' as u16) && ch <= (b'Z' as u16) {
        ch + 32
    } else {
        ch
    }
}

fn MatchesAsciiPrefixIgnoreCase(slice: &[u16], prefix: &[u8]) -> bool {
    if slice.len() < prefix.len() {
        return false;
    }
    for idx in 0..prefix.len() {
        if ToLowerAscii(slice[idx]) != (prefix[idx] as u16) {
            return false;
        }
    }
    true
}

fn WriteLowerProfileSuffix(profile: &ActiveProfile, out_buf: &mut [u16], start_idx: usize) {
    let mut pos: usize = start_idx;
    if profile.is_custom {
        for idx in 0..profile.name_len {
            if pos + 1 >= out_buf.len() {
                break;
            }
            out_buf[pos] = ToLowerAscii(profile.name_wide[idx]);
            pos += 1;
        }
    } else {
        let def_bytes: &[u8] = b"default";
        for idx in 0..def_bytes.len() {
            if pos + 1 >= out_buf.len() {
                break;
            }
            out_buf[pos] = def_bytes[idx] as u16;
            pos += 1;
        }
    }
    if pos < out_buf.len() {
        out_buf[pos] = 0;
    }
}

pub fn BuildProfileClassName(profile: &ActiveProfile, out_buf: &mut [u16; PROFILE_CLASS_CAP]) {
    let prefix: &[u8] = b"AetherVuMeterClass_";
    for idx in 0..prefix.len() {
        out_buf[idx] = prefix[idx] as u16;
    }
    WriteLowerProfileSuffix(profile, out_buf, prefix.len());
}

fn BuildProfileMutexName(profile: &ActiveProfile, out_buf: &mut [u16; MUTEX_NAME_CAP]) {
    let prefix: &[u8] = b"Local\\VUMeterRS_";
    for idx in 0..prefix.len() {
        out_buf[idx] = prefix[idx] as u16;
    }
    WriteLowerProfileSuffix(profile, out_buf, prefix.len());
}

pub fn AcquireProfileGuard(profile: &ActiveProfile) -> Option<ProfileInstanceGuard> {
    let mut mutex_buf: [u16; MUTEX_NAME_CAP] = [0u16; MUTEX_NAME_CAP];
    BuildProfileMutexName(profile, &mut mutex_buf);

    let handle: HANDLE = unsafe { CreateMutexW(null(), TRUE, mutex_buf.as_ptr()) };
    if handle.is_null() {
        return Some(ProfileInstanceGuard { mutex_handle: null_mut() });
    }

    let err_code: u32 = unsafe { GetLastError() };
    if err_code == ERROR_ALREADY_EXISTS {
        unsafe { let _ = CloseHandle(handle); }

        let mut cls_buf: [u16; PROFILE_CLASS_CAP] = [0u16; PROFILE_CLASS_CAP];
        BuildProfileClassName(profile, &mut cls_buf);
        let existing_hwnd: HWND = unsafe { FindWindowW(cls_buf.as_ptr(), null()) };
        if !existing_hwnd.is_null() {
            unsafe { let _ = PostMessageW(existing_hwnd, WM_APP_WAKE_INSTANCE, 0, 0); }
        }
        return None;
    }

    Some(ProfileInstanceGuard { mutex_handle: handle })
}

pub fn ReleaseProfileGuard(guard: &mut ProfileInstanceGuard) {
    if !guard.mutex_handle.is_null() {
        unsafe {
            let _ = ReleaseMutex(guard.mutex_handle);
            let _ = CloseHandle(guard.mutex_handle);
        }
        guard.mutex_handle = null_mut();
    }
}

fn CopySanitizedProfile(src: &[u16]) -> ActiveProfile {
    let mut prof: ActiveProfile = ActiveProfile {
        name_wide: [0u16; PROFILE_NAME_CAP],
        name_len:  0,
        is_custom: false,
    };

    for idx in 0..src.len() {
        if prof.name_len >= MAX_PROFILE_CHARS {
            break;
        }
        let ch: u16 = src[idx];
        if IsProfileSafeChar(ch) {
            prof.name_wide[prof.name_len] = ch;
            prof.name_len += 1;
        }
    }

    prof.name_wide[prof.name_len] = 0;
    prof.is_custom                = prof.name_len > 0;
    prof
}

fn NextWideToken(cmd: &[u16], cursor: &mut usize) -> Option<(usize, usize)> {
    let len: usize = cmd.len();
    while *cursor < len && IsAsciiSpace(cmd[*cursor]) {
        *cursor += 1;
    }
    if *cursor >= len {
        return None;
    }

    let in_quote: bool = cmd[*cursor] == (b'"' as u16);
    if in_quote {
        *cursor += 1;
    }
    let start: usize = *cursor;

    while *cursor < len {
        let ch: u16 = cmd[*cursor];
        if in_quote {
            if ch == (b'"' as u16) {
                let end: usize = *cursor;
                *cursor += 1;
                return Some((start, end));
            }
        } else if IsAsciiSpace(ch) {
            break;
        }
        *cursor += 1;
    }

    Some((start, *cursor))
}

pub fn ParseActiveProfile() -> ActiveProfile {
    let empty: ActiveProfile = ActiveProfile {
        name_wide: [0u16; PROFILE_NAME_CAP],
        name_len:  0,
        is_custom: false,
    };

    let raw_ptr: *const u16 = unsafe { GetCommandLineW() };
    if raw_ptr.is_null() {
        return empty;
    }

    let mut cmd_len: usize = 0;
    while cmd_len < MAX_CMDLINE_UNITS {
        let ch: u16 = unsafe { *raw_ptr.add(cmd_len) };
        if ch == 0 {
            break;
        }
        cmd_len += 1;
    }

    let     cmd_slice:    &[u16] = unsafe { core::slice::from_raw_parts(raw_ptr, cmd_len) };
    let mut cursor:       usize  = 0;
    let mut expect_value: bool   = false;

    let _exe_tok = NextWideToken(cmd_slice, &mut cursor);

    for _ in 0..64 {
        let Some((t0, t1)) = NextWideToken(cmd_slice, &mut cursor) else {
            break;
        };
        let tok: &[u16] = &cmd_slice[t0..t1];

        if expect_value {
            return CopySanitizedProfile(tok);
        }

        if tok.len() == 9 && MatchesAsciiPrefixIgnoreCase(tok, b"--profile") {
            expect_value = true;
        } else if tok.len() > 10 && MatchesAsciiPrefixIgnoreCase(tok, b"--profile=") {
            return CopySanitizedProfile(&tok[10..]);
        }
    }

    empty
}

pub fn LaunchProfileInstance(profile_name: &str) {
    let mut exe_buf: [u16; EXE_PATH_CAP] = [0u16; EXE_PATH_CAP];
    let     raw_len: usize               = unsafe {
        GetModuleFileNameW(null_mut(), exe_buf.as_mut_ptr(), (EXE_PATH_CAP - 2) as u32) as usize
    };
    if raw_len == 0 || raw_len >= EXE_PATH_CAP - 2 {
        return;
    }

    let mut arg_buf: [u16; 64]       = [0u16; 64];
    let mut writer:  StackWideWriter = StackWideWriter::New(&mut arg_buf);
    let _                            = write(&mut writer, format_args!("--profile {}", profile_name));

    unsafe {
        let _ = ShellExecuteW(
            null_mut(),
            wide_ptr!("open"),
            exe_buf.as_ptr(),
            arg_buf.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}