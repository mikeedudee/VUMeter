use core::fmt::write;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{BOOL, FALSE, HWND, LPARAM, TRUE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuItem, CreatePopupMenu, DestroyMenu, EnableMenuItem, EnumThreadWindows,
    GetClassNameW, GetMenuItemID, GetMenuState, GetSubMenu, HMENU, IsWindowVisible,
    MB_ICONINFORMATION, MB_OK, MENUITEMINFOW, MF_BYCOMMAND, MF_BYPOSITION, MF_CHECKED, MF_DISABLED,
    MF_ENABLED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MIIM_STRING,
    MessageBoxW, PostMessageW, SetForegroundWindow, SetMenuItemInfoW, TPM_LEFTALIGN, TPM_RETURNCMD,
    TPM_TOPALIGN, TrackPopupMenu, WM_CLOSE, WM_NULL,
};

use crate::audio::{
    AudioEndpointInfo, EndpointList, EnumerateEndpoints, ReadStreamStats, WideBuffersEqual,
};
use crate::ballistics::{
    BallisticsMode, CMD_CLIP_THRESH_DAC, CMD_CLIP_THRESH_STD, ClipThresholdPreset, DetectorMode,
    LedSourceMode, MeterMode, ReferenceLevel,
};
use crate::config::{
    CMD_ABOUT, CMD_ALWAYS_ON_TOP, CMD_BORDERLESS, CMD_CLICK_THROUGH, CMD_DET_DIRECT,
    CMD_DET_PEAK_MATCHED, CMD_DET_SMOOTH, CMD_EXIT_APP, CMD_FOLLOW_DEFAULT, CMD_HIDE_TASKBAR_TOGGLE,
    CMD_LAYOUT_DUAL_SINGLE, CMD_LAYOUT_HORIZ, CMD_LAYOUT_MONO, CMD_LAYOUT_VERT,
    CMD_MIN_TO_TRAY_TOGGLE, CMD_MODE_FAST, CMD_MODE_PPM, CMD_MODE_VU, CMD_NO_DEVICES,
    CMD_NUMERIC_READOUT, CMD_OPACITY_100, CMD_OPACITY_70, CMD_OPACITY_85, CMD_PLAYBACK_BASE,
    CMD_RECORD_BASE, CMD_REF_NEG12, CMD_REF_NEG14, CMD_REF_NEG18, CMD_REF_NEG6, CMD_RESET_DAILY_CAL,
    CMD_SHOW_HIDE_WINDOW, CMD_SIZE_LARGE, CMD_SIZE_MEDIUM, CMD_SIZE_SMALL, CMD_SIZE_XLARGE,
    CMD_START_WITH_WINDOWS, CMD_STUDIO_GHOST_TOGGLE, CMD_STUDIO_LED_DIGITAL, CMD_STUDIO_LED_HYBRID,
    CMD_STUDIO_LED_REDLINE, CMD_STUDIO_LED_TOGGLE, CMD_STUDIO_MODE_LUFS_M, CMD_STUDIO_MODE_LUFS_S,
    CMD_STUDIO_MODE_STD, CMD_STUDIO_MS_TOGGLE, CMD_STUDIO_PHASE_TOGGLE, CMD_STUDIO_RESET_LATCHES,
    CMD_STUDIO_TP_TOGGLE, CMD_THEME_AMBER, CMD_THEME_DARK, CMD_THEME_IVORY, CMD_TRAY_ICON_TOGGLE,
    DialTheme, LayoutMode, MAX_AUDIO_DEVICES, OpacityPreset, StackWideWriter,
};
use crate::geometry::LayoutPresetSize;
use crate::menu_help::{
    HideMenuHelp, LookupCommandHelp, LookupSubmenuHelp, ScheduleMenuHelp, SubmenuHelpKind,
};
use crate::persist::SaveSettings;
use crate::profile::{
    ActiveProfile, CMD_IDLE_DIM_TOGGLE, CMD_PROFILE_LAUNCH_AUX1, CMD_PROFILE_LAUNCH_AUX2,
    CMD_PROFILE_LAUNCH_MIC, CMD_PROFILE_LAUNCH_MSTR, CMD_TRIM_NEG12, CMD_TRIM_NEG3, CMD_TRIM_NEG6,
    CMD_TRIM_NEG9, CMD_TRIM_POS12, CMD_TRIM_POS3, CMD_TRIM_POS6, CMD_TRIM_POS9, CMD_TRIM_ZERO,
    LaunchProfileInstance, TrimLabel, TrimPreset,
};
use crate::scale::{
    CMD_SCALE_CLASSIC, CMD_SCALE_DIN, CMD_SCALE_EXTENDED, ScaleLabel, ScalePeakMatchedMenuLabel,
    ScaleRange,
};
use crate::startup::{IsStartWithWindowsEnabled, SetStartWithWindows};
use crate::state::AppState;
use crate::window::{
    ApplyDialTheme, ApplyInputTrim, ApplyLayoutMode, ApplyMeterSize, ApplyOpacity, ApplyScaleRange,
    ApplyStudioDspChange, EnableFollowDefaultPlayback, EnterModalLoop, ExitModalLoop,
    ResetStudioLatches, SelectAudioEndpoint, ToggleAlwaysOnTop, ToggleBorderless,
    ToggleClickThrough, ToggleHideTaskbar, ToggleIdleDim, ToggleMinimizeToTray, ToggleTrayIcon,
    ToggleWindowVisibilityFromTray,
};

const MF_MOUSESELECT_FLAG: u32 = 0x8000;

pub struct ActiveMenuSession {
    pub h_play:   HMENU,
    pub h_rec:    HMENU,
    pub h_ball:   HMENU,
    pub h_scale:  HMENU,
    pub h_studio: HMENU,
    pub h_trim:   HMENU,
    pub h_desk:   HMENU,
    pub h_prof:   HMENU,
    pub h_appear: HMENU,
    pub h_layout: HMENU,
    pub h_size:   HMENU,
    pub playback: EndpointList,
    pub record:   EndpointList,
}

fn ShowAboutDialog(hwnd: HWND, state_ptr: *mut AppState) {
    let mut msg_buf:     [u16; 512]      = [0u16; 512];
    let mut writer:      StackWideWriter = StackWideWriter::New(&mut msg_buf);
    let (sr_hz, ch_cnt): (u32, u32)      = ReadStreamStats();

    {
        let state: &AppState = unsafe { &*state_ptr };
        let _                = write(
            &mut writer,
            format_args!(
                "VUMeter (Native Rust Win32)\r\n\
                 Version {}\r\n\
                 Developer: Francis Mike John Camogao\r\n\r\n\
                 Shortcuts & Controls:\r\n\
                 Menu Tip: Right-click options to toggle without closing\r\n\
                 LED Latch Reset: Click LED / R / Space\r\n\
                 Click-Through Unlock: {}\r\n\r\n",
                env!("CARGO_PKG_VERSION"),
                state.hotkey_label,
            ),
        );

        if let Some(ep) = &state.audio.active_endpoint {
            let mode_str: &str = if ep.is_loopback {
                if state.follow_default_playback { "Loopback, Auto-Follow" } else { "Loopback" }
            } else {
                "Capture"
            };
            let _ = write(&mut writer, format_args!("Active Device: "));
            writer.PushWideSlice(&ep.name_wide);
            let _ = write(&mut writer, format_args!("\r\nStream: {} Hz | {} ch ({})", sr_hz, ch_cnt, mode_str));
        } else {
            let _ = write(&mut writer, format_args!("Active Device: None"));
        }
    }

    EnterModalLoop(hwnd, unsafe { &mut *state_ptr });
    let _res: i32 = unsafe {
        MessageBoxW(hwnd, msg_buf.as_ptr(), wide_ptr!("About VUMeter"), MB_OK | MB_ICONINFORMATION)
    };
    ExitModalLoop(hwnd, unsafe { &mut *state_ptr });
}

fn CheckFlag(cond: bool) -> u32 {
    if cond { MF_CHECKED } else { MF_UNCHECKED }
}

fn SetItemCheck(h_menu: HMENU, cmd_id: u32, checked: bool) {
    if !h_menu.is_null() {
        unsafe { let _ = CheckMenuItem(h_menu, cmd_id, MF_BYCOMMAND | CheckFlag(checked)); }
    }
}

fn SetItemEnabled(h_menu: HMENU, cmd_id: u32, enabled: bool) {
    if !h_menu.is_null() {
        let flag: u32 = if enabled { MF_ENABLED } else { MF_GRAYED };
        unsafe { let _ = EnableMenuItem(h_menu, cmd_id, MF_BYCOMMAND | flag); }
    }
}

fn UpdateMenuItemText(h_menu: HMENU, item: u32, by_pos: bool, text_ptr: *mut u16) {
    if h_menu.is_null() {
        return;
    }
    let mut mii: MENUITEMINFOW = unsafe { zeroed() };
    mii.cbSize     = size_of::<MENUITEMINFOW>() as u32;
    mii.fMask      = MIIM_STRING;
    mii.dwTypeData = text_ptr;
    unsafe {
        let _ = SetMenuItemInfoW(h_menu, item, if by_pos { TRUE } else { FALSE }, &mii);
    }
}

fn BuildDeviceSubmenu(
    list:             &EndpointList,
    base_cmd:         u32,
    active_ep:        Option<&AudioEndpointInfo>,
    include_autofoll: bool,
    is_following:     bool,
) -> HMENU {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return null_mut();
    }

    if include_autofoll {
        unsafe {
            let _ = AppendMenuW(
                h_sub,
                MF_STRING | CheckFlag(is_following),
                CMD_FOLLOW_DEFAULT as usize,
                wide_ptr!("Follow Windows Default (Auto-Switch)"),
            );
            let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        }
    }

    if list.count == 0 {
        unsafe {
            let _ = AppendMenuW(h_sub, MF_STRING | MF_GRAYED, CMD_NO_DEVICES as usize, wide_ptr!("No Active Devices"));
        }
        return h_sub;
    }

    let limit: usize = list.count.min(MAX_AUDIO_DEVICES);
    for idx in 0..limit {
        let ep:        &AudioEndpointInfo = &list.items[idx];
        let is_active: bool               = match active_ep {
            Some(cur) => cur.is_loopback == ep.is_loopback && WideBuffersEqual(&cur.id_wide, &ep.id_wide),
            None      => false,
        };
        unsafe {
            let _ = AppendMenuW(
                h_sub,
                MF_STRING | CheckFlag(is_active),
                (base_cmd + idx as u32) as usize,
                ep.name_wide.as_ptr(),
            );
        }
    }

    h_sub
}

fn BuildScaleSubmenu(active: ScaleRange) -> HMENU {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return null_mut();
    }

    unsafe {
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(active == ScaleRange::ClassicVu),      CMD_SCALE_CLASSIC as usize,  wide_ptr!("Classic VU (-20 to +3 VU)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(active == ScaleRange::ExtendedStudio), CMD_SCALE_EXTENDED as usize, wide_ptr!("Extended Studio (-40 to +6 dB)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(active == ScaleRange::DinBroadcast),   CMD_SCALE_DIN as usize,      wide_ptr!("Broadcast DIN 45406 (-50 to +5 dB)"));
    }

    h_sub
}

fn BuildBallisticsSubmenu(state: &AppState) -> (HMENU, HMENU) {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return (null_mut(), null_mut());
    }

    let     h_scale:      HMENU           = BuildScaleSubmenu(state.ballistics.scale_range);
    let     is_lufs:      bool            = state.ballistics.meter_mode != MeterMode::Standard;
    let     is_peak:      bool            = state.ballistics.detector == DetectorMode::PeakMatched;
    let     std_gray:     u32             = if is_lufs { MF_GRAYED } else { 0 };
    let     ref_gray:     u32             = if !is_lufs && is_peak { MF_GRAYED } else { 0 };
    let     peak_label:   *const u16      = ScalePeakMatchedMenuLabel(state.ballistics.scale_range);
    let mut scale_buf:    [u16; 64]       = [0u16; 64];
    let mut scale_writer: StackWideWriter = StackWideWriter::New(&mut scale_buf);
    let _                                 = write(&mut scale_writer, format_args!("Scale Range ({})", ScaleLabel(state.ballistics.scale_range)));

    unsafe {
        if !h_scale.is_null() {
            let _ = AppendMenuW(h_sub, MF_POPUP | MF_STRING, h_scale as usize, scale_buf.as_ptr());
            let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        }
        let _ = AppendMenuW(h_sub, MF_STRING | std_gray | CheckFlag(state.ballistics.mode == BallisticsMode::AnsiVu),       CMD_MODE_VU as usize,          wide_ptr!("Physics: ANSI C16.5 VU (300 ms)"));
        let _ = AppendMenuW(h_sub, MF_STRING | std_gray | CheckFlag(state.ballistics.mode == BallisticsMode::BroadcastPpm), CMD_MODE_PPM as usize,         wide_ptr!("Physics: Broadcast PPM (Daily Default)"));
        let _ = AppendMenuW(h_sub, MF_STRING | std_gray | CheckFlag(state.ballistics.mode == BallisticsMode::FastPeak),     CMD_MODE_FAST as usize,        wide_ptr!("Physics: Fast Peak"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | std_gray | CheckFlag(state.ballistics.detector == DetectorMode::DirectRms),   CMD_DET_DIRECT as usize,       wide_ptr!("Detector: Direct RMS (10 ms)"));
        let _ = AppendMenuW(h_sub, MF_STRING | std_gray | CheckFlag(state.ballistics.detector == DetectorMode::SmoothedRms), CMD_DET_SMOOTH as usize,       wide_ptr!("Detector: Smoothed RMS (80 ms Buffer)"));
        let _ = AppendMenuW(h_sub, MF_STRING | std_gray | CheckFlag(is_peak),                                                CMD_DET_PEAK_MATCHED as usize, peak_label);
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | ref_gray | CheckFlag(state.ballistics.reference == ReferenceLevel::Neg18Dbfs), CMD_REF_NEG18 as usize, wide_ptr!("0 Ref: -18 dBFS / LUFS (Studio)"));
        let _ = AppendMenuW(h_sub, MF_STRING | ref_gray | CheckFlag(state.ballistics.reference == ReferenceLevel::Neg14Dbfs), CMD_REF_NEG14 as usize, wide_ptr!("0 Ref: -14 dBFS / LUFS (Mastered)"));
        let _ = AppendMenuW(h_sub, MF_STRING | ref_gray | CheckFlag(state.ballistics.reference == ReferenceLevel::Neg12Dbfs), CMD_REF_NEG12 as usize, wide_ptr!("0 Ref: -12 dBFS / LUFS (Hot)"));
        let _ = AppendMenuW(h_sub, MF_STRING | ref_gray | CheckFlag(state.ballistics.reference == ReferenceLevel::Neg6Dbfs),  CMD_REF_NEG6 as usize,  wide_ptr!("0 Ref: -6 dBFS / LUFS (Consumer)"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING, CMD_RESET_DAILY_CAL as usize, wide_ptr!("Reset to Daily Default (Studio + PPM + DAC-Safe)"));
    }

    (h_sub, h_scale)
}

fn BuildInputTrimSubmenu(active: TrimPreset) -> HMENU {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return null_mut();
    }

    let entries: [(TrimPreset, u32, *const u16); 9] = [
        (TrimPreset::Pos12Db, CMD_TRIM_POS12, wide_ptr!("+12 dB (Boost)")),
        (TrimPreset::Pos9Db,  CMD_TRIM_POS9,  wide_ptr!("+9 dB")),
        (TrimPreset::Pos6Db,  CMD_TRIM_POS6,  wide_ptr!("+6 dB")),
        (TrimPreset::Pos3Db,  CMD_TRIM_POS3,  wide_ptr!("+3 dB")),
        (TrimPreset::ZeroDb,  CMD_TRIM_ZERO,  wide_ptr!("0 dB (Unity Bypass)")),
        (TrimPreset::Neg3Db,  CMD_TRIM_NEG3,  wide_ptr!("-3 dB")),
        (TrimPreset::Neg6Db,  CMD_TRIM_NEG6,  wide_ptr!("-6 dB")),
        (TrimPreset::Neg9Db,  CMD_TRIM_NEG9,  wide_ptr!("-9 dB")),
        (TrimPreset::Neg12Db, CMD_TRIM_NEG12, wide_ptr!("-12 dB (Attenuate)")),
    ];

    for idx in 0..entries.len() {
        let (preset, cmd_id, label_ptr): (TrimPreset, u32, *const u16) = entries[idx];
        unsafe {
            let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(active == preset), cmd_id as usize, label_ptr);
        }
    }

    h_sub
}

fn BuildStudioDspSubmenu(state: &AppState) -> (HMENU, HMENU) {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return (null_mut(), null_mut());
    }

    let     h_trim:      HMENU           = BuildInputTrimSubmenu(state.input_trim);
    let     led_gray:    u32             = if state.ballistics.show_clip_led { 0 } else { MF_GRAYED };
    let     thr_gray:    u32             = if state.ballistics.show_clip_led && state.ballistics.led_source != LedSourceMode::Redline { 0 } else { MF_GRAYED };
    let mut trim_label:  [u16; 64]       = [0u16; 64];
    let mut trim_writer: StackWideWriter = StackWideWriter::New(&mut trim_label);
    let _                                = write(&mut trim_writer, format_args!("Input Trim ({})", TrimLabel(state.input_trim)));

    unsafe {
        if !h_trim.is_null() {
            let _ = AppendMenuW(h_sub, MF_POPUP | MF_STRING, h_trim as usize, trim_label.as_ptr());
            let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        }
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.is_mid_side),                 CMD_STUDIO_MS_TOGGLE as usize,    wide_ptr!("Channel Mode: Mid / Side (M/S)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.ballistics.use_true_peak),    CMD_STUDIO_TP_TOGGLE as usize,    wide_ptr!("True Peak (4x Oversampling dBTP)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.ballistics.show_clip_led),    CMD_STUDIO_LED_TOGGLE as usize,   wide_ptr!("Overload Clip LEDs"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.ballistics.show_ghost),       CMD_STUDIO_GHOST_TOGGLE as usize, wide_ptr!("Peak-Hold Ghost Needle"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.ballistics.show_phase_strip), CMD_STUDIO_PHASE_TOGGLE as usize, wide_ptr!("Phase Correlation Strip (-1 to +1)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.ballistics.show_numeric),     CMD_NUMERIC_READOUT as usize,     wide_ptr!("Numeric Readout (dB / Peak Hold)"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | led_gray | CheckFlag(state.ballistics.led_source == LedSourceMode::Hybrid),      CMD_STUDIO_LED_HYBRID as usize,  wide_ptr!("LED Source: Hybrid (0+ Soft Red / Clip Bright Red)"));
        let _ = AppendMenuW(h_sub, MF_STRING | led_gray | CheckFlag(state.ballistics.led_source == LedSourceMode::Redline),     CMD_STUDIO_LED_REDLINE as usize, wide_ptr!("LED Source: Redline (0+ Sustained)"));
        let _ = AppendMenuW(h_sub, MF_STRING | led_gray | CheckFlag(state.ballistics.led_source == LedSourceMode::DigitalClip), CMD_STUDIO_LED_DIGITAL as usize, wide_ptr!("LED Source: Digital Clip (Warn / Latch)"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | thr_gray | CheckFlag(state.ballistics.clip_thresh == ClipThresholdPreset::Standard), CMD_CLIP_THRESH_STD as usize, wide_ptr!("Clip Threshold: Standard (-1.0 / 0.0 dBFS)"));
        let _ = AppendMenuW(h_sub, MF_STRING | thr_gray | CheckFlag(state.ballistics.clip_thresh == ClipThresholdPreset::DacSafe),  CMD_CLIP_THRESH_DAC as usize, wide_ptr!("Clip Threshold: DAC-Safe (-2.0 / -0.3 dBFS)"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.ballistics.meter_mode == MeterMode::Standard),      CMD_STUDIO_MODE_STD as usize,    wide_ptr!("Meter Mode: Standard (VU / PPM)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.ballistics.meter_mode == MeterMode::LufsMomentary), CMD_STUDIO_MODE_LUFS_M as usize, wide_ptr!("Meter Mode: LUFS Momentary (400 ms)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.ballistics.meter_mode == MeterMode::LufsShortTerm), CMD_STUDIO_MODE_LUFS_S as usize, wide_ptr!("Meter Mode: LUFS Short-Term (3.0 s)"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING, CMD_STUDIO_RESET_LATCHES as usize, wide_ptr!("Reset Clip && Peak Latches"));
    }

    (h_sub, h_trim)
}

fn BuildProfilesSubmenu(profile: &ActiveProfile) -> HMENU {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return null_mut();
    }

    let mut active_buf: [u16; 72]       = [0u16; 72];
    let mut writer:     StackWideWriter = StackWideWriter::New(&mut active_buf);
    if profile.is_custom {
        let _ = write(&mut writer, format_args!("Active: "));
        writer.PushWideSlice(&profile.name_wide);
        let _ = write(&mut writer, format_args!(" (.ini isolated)"));
    } else {
        let _ = write(&mut writer, format_args!("Active: Default (vumeter.ini)"));
    }

    unsafe {
        let _ = AppendMenuW(h_sub, MF_STRING | MF_GRAYED, 0, active_buf.as_ptr());
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING, CMD_PROFILE_LAUNCH_MSTR as usize, wide_ptr!("Launch Profile: Master (--profile master)"));
        let _ = AppendMenuW(h_sub, MF_STRING, CMD_PROFILE_LAUNCH_MIC as usize,  wide_ptr!("Launch Profile: Mic (--profile mic)"));
        let _ = AppendMenuW(h_sub, MF_STRING, CMD_PROFILE_LAUNCH_AUX1 as usize, wide_ptr!("Launch Profile: Aux 1 (--profile aux1)"));
        let _ = AppendMenuW(h_sub, MF_STRING, CMD_PROFILE_LAUNCH_AUX2 as usize, wide_ptr!("Launch Profile: Aux 2 (--profile aux2)"));
    }

    h_sub
}

fn BuildDesktopSubmenu(state: &AppState) -> (HMENU, HMENU) {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return (null_mut(), null_mut());
    }

    let     h_prof:    HMENU           = BuildProfilesSubmenu(&state.profile);
    let     start_win: bool            = IsStartWithWindowsEnabled(&state.profile);
    let     tray_gray: u32             = if state.show_tray_icon { 0 } else { MF_GRAYED };
    let mut ct_label:  [u16; 64]       = [0u16; 64];
    let mut ct_writer: StackWideWriter = StackWideWriter::New(&mut ct_label);
    let _                              = write(&mut ct_writer, format_args!("Click-Through Overlay ({})", state.hotkey_label));

    unsafe {
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.show_tray_icon),               CMD_TRAY_ICON_TOGGLE as usize,    wide_ptr!("System Tray Icon"));
        let _ = AppendMenuW(h_sub, MF_STRING | tray_gray | CheckFlag(state.minimize_to_tray), CMD_MIN_TO_TRAY_TOGGLE as usize,  wide_ptr!("Minimize to System Tray"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.hide_taskbar),                 CMD_HIDE_TASKBAR_TOGGLE as usize, wide_ptr!("Hide Taskbar Button (Tray-Only)"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.is_click_through),             CMD_CLICK_THROUGH as usize,       ct_label.as_ptr());
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.is_always_on_top),             CMD_ALWAYS_ON_TOP as usize,       wide_ptr!("Always on Top"));
        if !h_prof.is_null() {
            let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
            let _ = AppendMenuW(h_sub, MF_POPUP | MF_STRING, h_prof as usize, wide_ptr!("Multi-Instance Profiles"));
        }
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(start_win),                          CMD_START_WITH_WINDOWS as usize,  wide_ptr!("Start with Windows"));
    }

    (h_sub, h_prof)
}

fn BuildAppearanceSubmenu(state: &AppState) -> HMENU {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return null_mut();
    }

    unsafe {
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.theme == DialTheme::VintageIvory),  CMD_THEME_IVORY as usize, wide_ptr!("Theme: Vintage Ivory"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.theme == DialTheme::WarmAmber),     CMD_THEME_AMBER as usize, wide_ptr!("Theme: Warm Studio Amber"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.theme == DialTheme::DarkBroadcast), CMD_THEME_DARK as usize,  wide_ptr!("Theme: Dark Broadcast"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.opacity == OpacityPreset::Opaque100), CMD_OPACITY_100 as usize, wide_ptr!("Opacity: 100%"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.opacity == OpacityPreset::Alpha85),   CMD_OPACITY_85 as usize,  wide_ptr!("Opacity: 85%"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.opacity == OpacityPreset::Alpha70),   CMD_OPACITY_70 as usize,  wide_ptr!("Opacity: 70%"));
        let _ = AppendMenuW(h_sub, MF_SEPARATOR, 0, null());
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.idle_dim_enabled), CMD_IDLE_DIM_TOGGLE as usize, wide_ptr!("Idle Lamp Dimming (10 s Silence)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(state.is_borderless),    CMD_BORDERLESS as usize,      wide_ptr!("Borderless Mode (Drag to Move, Top-Left Click)"));
    }

    h_sub
}

fn BuildLayoutSubmenu(layout_mode: LayoutMode) -> HMENU {
    let h_sub: HMENU = unsafe { CreatePopupMenu() };
    if h_sub.is_null() {
        return null_mut();
    }

    unsafe {
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(layout_mode == LayoutMode::HorizontalStereo), CMD_LAYOUT_HORIZ as usize,       wide_ptr!("Horizontal Stereo (L | R)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(layout_mode == LayoutMode::VerticalStack),    CMD_LAYOUT_VERT as usize,        wide_ptr!("Vertical Stack (L / R)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(layout_mode == LayoutMode::SingleMono),       CMD_LAYOUT_MONO as usize,        wide_ptr!("Single Mono (L + R)"));
        let _ = AppendMenuW(h_sub, MF_STRING | CheckFlag(layout_mode == LayoutMode::SingleDualNeedle), CMD_LAYOUT_DUAL_SINGLE as usize, wide_ptr!("Single Dual-Needle (L && R)"));
    }

    h_sub
}

fn BuildSizeSubmenu(layout_mode: LayoutMode, active_idx: Option<usize>) -> HMENU {
    let h_size: HMENU = unsafe { CreatePopupMenu() };
    if h_size.is_null() {
        return null_mut();
    }

    let names:   [&str; 4] = ["Small", "Medium", "Large", "Extra Large"];
    let cmd_ids: [u32; 4]  = [CMD_SIZE_SMALL, CMD_SIZE_MEDIUM, CMD_SIZE_LARGE, CMD_SIZE_XLARGE];

    for idx in 0..4 {
        let (pw, ph):   (u32, u32)      = LayoutPresetSize(layout_mode, idx);
        let mut label:  [u16; 40]       = [0u16; 40];
        let mut writer: StackWideWriter = StackWideWriter::New(&mut label);
        let _                           = write(&mut writer, format_args!("{} ({} x {})", names[idx], pw, ph));

        unsafe {
            let _ = AppendMenuW(h_size, MF_STRING | CheckFlag(active_idx == Some(idx)), cmd_ids[idx] as usize, label.as_ptr());
        }
    }

    h_size
}

unsafe extern "system" fn RefreshMenuWindowProc(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) != FALSE {
        let mut cls_buf: [u16; 16] = [0u16; 16];
        let     len:     i32       = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        if len == 6
            && cls_buf[0] == (b'#' as u16)
            && cls_buf[1] == (b'3' as u16)
            && cls_buf[2] == (b'2' as u16)
            && cls_buf[3] == (b'7' as u16)
            && cls_buf[4] == (b'6' as u16)
            && cls_buf[5] == (b'8' as u16)
        {
            let _ = InvalidateRect(hwnd, null(), TRUE);
            let _ = UpdateWindow(hwnd);
        }
    }
    TRUE
}

fn RefreshVisiblePopupMenus() {
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(RefreshMenuWindowProc), 0);
    }
}

fn SyncDeviceSubmenuChecks(
    h_menu:    HMENU,
    list:      &EndpointList,
    base_cmd:  u32,
    active_ep: Option<&AudioEndpointInfo>,
) {
    let limit: usize = list.count.min(MAX_AUDIO_DEVICES);
    for idx in 0..limit {
        let ep:        &AudioEndpointInfo = &list.items[idx];
        let is_active: bool               = match active_ep {
            Some(cur) => cur.is_loopback == ep.is_loopback && WideBuffersEqual(&cur.id_wide, &ep.id_wide),
            None      => false,
        };
        SetItemCheck(h_menu, base_cmd + (idx as u32), is_active);
    }
}

fn SyncOpenMenuVisuals(state: &AppState, session: &ActiveMenuSession) {
    let active_ref: Option<&AudioEndpointInfo> = state.audio.active_endpoint.as_ref();
    SetItemCheck(session.h_play, CMD_FOLLOW_DEFAULT, state.follow_default_playback);
    SyncDeviceSubmenuChecks(session.h_play, &session.playback, CMD_PLAYBACK_BASE, active_ref);
    SyncDeviceSubmenuChecks(session.h_rec,  &session.record,   CMD_RECORD_BASE,   active_ref);

    let is_lufs:    bool = state.ballistics.meter_mode != MeterMode::Standard;
    let is_peak:    bool = state.ballistics.detector == DetectorMode::PeakMatched;
    let std_enable: bool = !is_lufs;
    let ref_enable: bool = is_lufs || !is_peak;

    SetItemCheck(session.h_scale, CMD_SCALE_CLASSIC,  state.ballistics.scale_range == ScaleRange::ClassicVu);
    SetItemCheck(session.h_scale, CMD_SCALE_EXTENDED, state.ballistics.scale_range == ScaleRange::ExtendedStudio);
    SetItemCheck(session.h_scale, CMD_SCALE_DIN,      state.ballistics.scale_range == ScaleRange::DinBroadcast);

    let mut scale_buf:    [u16; 64]       = [0u16; 64];
    let mut scale_writer: StackWideWriter = StackWideWriter::New(&mut scale_buf);
    let _                                 = write(&mut scale_writer, format_args!("Scale Range ({})", ScaleLabel(state.ballistics.scale_range)));
    UpdateMenuItemText(session.h_ball, 0, true, scale_buf.as_mut_ptr());

    let mut peak_buf:    [u16; 64]       = [0u16; 64];
    let mut peak_writer: StackWideWriter = StackWideWriter::New(&mut peak_buf);
    let     peak_text:   &str            = match state.ballistics.scale_range {
        ScaleRange::ClassicVu      => "Detector: Peak-Matched (0 dBFS = +3 VU)",
        ScaleRange::ExtendedStudio => "Detector: Peak-Matched (0 dBFS = +6 dB)",
        ScaleRange::DinBroadcast   => "Detector: Peak-Matched (0 dBFS = +5 dB)",
    };
    let _ = write(&mut peak_writer, format_args!("{}", peak_text));
    UpdateMenuItemText(session.h_ball, CMD_DET_PEAK_MATCHED, false, peak_buf.as_mut_ptr());

    SetItemCheck(session.h_ball, CMD_MODE_VU,          state.ballistics.mode == BallisticsMode::AnsiVu);
    SetItemCheck(session.h_ball, CMD_MODE_PPM,         state.ballistics.mode == BallisticsMode::BroadcastPpm);
    SetItemCheck(session.h_ball, CMD_MODE_FAST,        state.ballistics.mode == BallisticsMode::FastPeak);
    SetItemCheck(session.h_ball, CMD_DET_DIRECT,       state.ballistics.detector == DetectorMode::DirectRms);
    SetItemCheck(session.h_ball, CMD_DET_SMOOTH,       state.ballistics.detector == DetectorMode::SmoothedRms);
    SetItemCheck(session.h_ball, CMD_DET_PEAK_MATCHED, is_peak);
    SetItemCheck(session.h_ball, CMD_REF_NEG18,        state.ballistics.reference == ReferenceLevel::Neg18Dbfs);
    SetItemCheck(session.h_ball, CMD_REF_NEG14,        state.ballistics.reference == ReferenceLevel::Neg14Dbfs);
    SetItemCheck(session.h_ball, CMD_REF_NEG12,        state.ballistics.reference == ReferenceLevel::Neg12Dbfs);
    SetItemCheck(session.h_ball, CMD_REF_NEG6,         state.ballistics.reference == ReferenceLevel::Neg6Dbfs);

    SetItemEnabled(session.h_ball, CMD_MODE_VU,          std_enable);
    SetItemEnabled(session.h_ball, CMD_MODE_PPM,         std_enable);
    SetItemEnabled(session.h_ball, CMD_MODE_FAST,        std_enable);
    SetItemEnabled(session.h_ball, CMD_DET_DIRECT,       std_enable);
    SetItemEnabled(session.h_ball, CMD_DET_SMOOTH,       std_enable);
    SetItemEnabled(session.h_ball, CMD_DET_PEAK_MATCHED, std_enable);
    SetItemEnabled(session.h_ball, CMD_REF_NEG18,        ref_enable);
    SetItemEnabled(session.h_ball, CMD_REF_NEG14,        ref_enable);
    SetItemEnabled(session.h_ball, CMD_REF_NEG12,        ref_enable);
    SetItemEnabled(session.h_ball, CMD_REF_NEG6,         ref_enable);

    let trim_cmds: [(TrimPreset, u32); 9] = [
        (TrimPreset::Neg12Db, CMD_TRIM_NEG12),
        (TrimPreset::Neg9Db,  CMD_TRIM_NEG9),
        (TrimPreset::Neg6Db,  CMD_TRIM_NEG6),
        (TrimPreset::Neg3Db,  CMD_TRIM_NEG3),
        (TrimPreset::ZeroDb,  CMD_TRIM_ZERO),
        (TrimPreset::Pos3Db,  CMD_TRIM_POS3),
        (TrimPreset::Pos6Db,  CMD_TRIM_POS6),
        (TrimPreset::Pos9Db,  CMD_TRIM_POS9),
        (TrimPreset::Pos12Db, CMD_TRIM_POS12),
    ];
    for idx in 0..trim_cmds.len() {
        SetItemCheck(session.h_trim, trim_cmds[idx].1, state.input_trim == trim_cmds[idx].0);
    }

    let mut trim_buf:    [u16; 64]       = [0u16; 64];
    let mut trim_writer: StackWideWriter = StackWideWriter::New(&mut trim_buf);
    let _                                = write(&mut trim_writer, format_args!("Input Trim ({})", TrimLabel(state.input_trim)));
    UpdateMenuItemText(session.h_studio, 0, true, trim_buf.as_mut_ptr());

    let led_enable: bool = state.ballistics.show_clip_led;
    let thr_enable: bool = led_enable && state.ballistics.led_source != LedSourceMode::Redline;

    SetItemCheck(session.h_studio, CMD_STUDIO_MS_TOGGLE,    state.is_mid_side);
    SetItemCheck(session.h_studio, CMD_STUDIO_TP_TOGGLE,    state.ballistics.use_true_peak);
    SetItemCheck(session.h_studio, CMD_STUDIO_LED_TOGGLE,   state.ballistics.show_clip_led);
    SetItemCheck(session.h_studio, CMD_STUDIO_GHOST_TOGGLE, state.ballistics.show_ghost);
    SetItemCheck(session.h_studio, CMD_STUDIO_PHASE_TOGGLE, state.ballistics.show_phase_strip);
    SetItemCheck(session.h_studio, CMD_NUMERIC_READOUT,     state.ballistics.show_numeric);
    SetItemCheck(session.h_studio, CMD_STUDIO_LED_HYBRID,   state.ballistics.led_source == LedSourceMode::Hybrid);
    SetItemCheck(session.h_studio, CMD_STUDIO_LED_REDLINE,  state.ballistics.led_source == LedSourceMode::Redline);
    SetItemCheck(session.h_studio, CMD_STUDIO_LED_DIGITAL,  state.ballistics.led_source == LedSourceMode::DigitalClip);
    SetItemCheck(session.h_studio, CMD_CLIP_THRESH_STD,     state.ballistics.clip_thresh == ClipThresholdPreset::Standard);
    SetItemCheck(session.h_studio, CMD_CLIP_THRESH_DAC,     state.ballistics.clip_thresh == ClipThresholdPreset::DacSafe);
    SetItemCheck(session.h_studio, CMD_STUDIO_MODE_STD,     state.ballistics.meter_mode == MeterMode::Standard);
    SetItemCheck(session.h_studio, CMD_STUDIO_MODE_LUFS_M,  state.ballistics.meter_mode == MeterMode::LufsMomentary);
    SetItemCheck(session.h_studio, CMD_STUDIO_MODE_LUFS_S,  state.ballistics.meter_mode == MeterMode::LufsShortTerm);

    SetItemEnabled(session.h_studio, CMD_STUDIO_LED_HYBRID,  led_enable);
    SetItemEnabled(session.h_studio, CMD_STUDIO_LED_REDLINE, led_enable);
    SetItemEnabled(session.h_studio, CMD_STUDIO_LED_DIGITAL, led_enable);
    SetItemEnabled(session.h_studio, CMD_CLIP_THRESH_STD,    thr_enable);
    SetItemEnabled(session.h_studio, CMD_CLIP_THRESH_DAC,    thr_enable);

    SetItemCheck(session.h_desk,   CMD_TRAY_ICON_TOGGLE,    state.show_tray_icon);
    SetItemCheck(session.h_desk,   CMD_MIN_TO_TRAY_TOGGLE,  state.minimize_to_tray);
    SetItemEnabled(session.h_desk, CMD_MIN_TO_TRAY_TOGGLE,  state.show_tray_icon);
    SetItemCheck(session.h_desk,   CMD_HIDE_TASKBAR_TOGGLE, state.hide_taskbar);
    SetItemCheck(session.h_desk,   CMD_CLICK_THROUGH,       state.is_click_through);
    SetItemCheck(session.h_desk,   CMD_ALWAYS_ON_TOP,       state.is_always_on_top);
    SetItemCheck(session.h_desk,   CMD_START_WITH_WINDOWS,  IsStartWithWindowsEnabled(&state.profile));

    SetItemCheck(session.h_appear, CMD_THEME_IVORY,     state.theme == DialTheme::VintageIvory);
    SetItemCheck(session.h_appear, CMD_THEME_AMBER,     state.theme == DialTheme::WarmAmber);
    SetItemCheck(session.h_appear, CMD_THEME_DARK,      state.theme == DialTheme::DarkBroadcast);
    SetItemCheck(session.h_appear, CMD_OPACITY_100,     state.opacity == OpacityPreset::Opaque100);
    SetItemCheck(session.h_appear, CMD_OPACITY_85,      state.opacity == OpacityPreset::Alpha85);
    SetItemCheck(session.h_appear, CMD_OPACITY_70,      state.opacity == OpacityPreset::Alpha70);
    SetItemCheck(session.h_appear, CMD_IDLE_DIM_TOGGLE, state.idle_dim_enabled);
    SetItemCheck(session.h_appear, CMD_BORDERLESS,      state.is_borderless);

    SetItemCheck(session.h_layout, CMD_LAYOUT_HORIZ,       state.layout_mode == LayoutMode::HorizontalStereo);
    SetItemCheck(session.h_layout, CMD_LAYOUT_VERT,        state.layout_mode == LayoutMode::VerticalStack);
    SetItemCheck(session.h_layout, CMD_LAYOUT_MONO,        state.layout_mode == LayoutMode::SingleMono);
    SetItemCheck(session.h_layout, CMD_LAYOUT_DUAL_SINGLE, state.layout_mode == LayoutMode::SingleDualNeedle);

    let size_names: [&str; 4] = ["Small", "Medium", "Large", "Extra Large"];
    let size_cmds:  [u32; 4]  = [CMD_SIZE_SMALL, CMD_SIZE_MEDIUM, CMD_SIZE_LARGE, CMD_SIZE_XLARGE];
    for idx in 0..4 {
        let (pw, ph):   (u32, u32)      = LayoutPresetSize(state.layout_mode, idx);
        let mut label:  [u16; 40]       = [0u16; 40];
        let mut writer: StackWideWriter = StackWideWriter::New(&mut label);
        let _                           = write(&mut writer, format_args!("{} ({} x {})", size_names[idx], pw, ph));
        UpdateMenuItemText(session.h_size, size_cmds[idx], false, label.as_mut_ptr());
        SetItemCheck(session.h_size, size_cmds[idx], state.active_size_idx == Some(idx));
    }

    RefreshVisiblePopupMenus();
}

fn ResolveSubmenuHelpKind(session: &ActiveMenuSession, h_sub: HMENU) -> Option<SubmenuHelpKind> {
    if h_sub.is_null() {
        return None;
    }
    if h_sub == session.h_play   { return Some(SubmenuHelpKind::PlaybackDevices); }
    if h_sub == session.h_rec    { return Some(SubmenuHelpKind::RecordingDevices); }
    if h_sub == session.h_ball   { return Some(SubmenuHelpKind::BallisticsCalibration); }
    if h_sub == session.h_scale  { return Some(SubmenuHelpKind::ScaleRange); }
    if h_sub == session.h_studio { return Some(SubmenuHelpKind::StudioDsp); }
    if h_sub == session.h_trim   { return Some(SubmenuHelpKind::InputTrim); }
    if h_sub == session.h_desk   { return Some(SubmenuHelpKind::DesktopTray); }
    if h_sub == session.h_prof   { return Some(SubmenuHelpKind::MultiInstanceProfiles); }
    if h_sub == session.h_appear { return Some(SubmenuHelpKind::AppearanceTheme); }
    if h_sub == session.h_layout { return Some(SubmenuHelpKind::MeterLayout); }
    if h_sub == session.h_size   { return Some(SubmenuHelpKind::MeterSize); }
    None
}

pub fn HandleMenuSelect(_hwnd: HWND, state_ptr: *mut AppState, wparam: WPARAM, lparam: LPARAM) {
    let state:       &mut AppState = unsafe { &mut *state_ptr };
    let item_or_pos: u32           = (wparam as usize & 0xFFFF) as u32;
    let flags:       u32           = ((wparam as usize >> 16) & 0xFFFF) as u32;
    let h_menu:      HMENU         = lparam as HMENU;

    if state.active_menu.is_null() || h_menu.is_null() || flags == 0xFFFF || (flags & MF_SEPARATOR) != 0 {
        HideMenuHelp(&mut state.menu_help);
        return;
    }

    let session:         &ActiveMenuSession = unsafe { &*state.active_menu };
    let require_menu_pt: bool               = (flags & MF_MOUSESELECT_FLAG) != 0;

    let help_text: &'static str = if (flags & MF_POPUP) != 0 {
        let h_sub: HMENU = unsafe { GetSubMenu(h_menu, item_or_pos as i32) };
        match ResolveSubmenuHelpKind(session, h_sub) {
            Some(kind) => LookupSubmenuHelp(kind),
            None       => "",
        }
    } else {
        LookupCommandHelp(item_or_pos)
    };

    if help_text.is_empty() {
        HideMenuHelp(&mut state.menu_help);
    } else {
        ScheduleMenuHelp(&mut state.menu_help, help_text, require_menu_pt);
    }
}

fn CanRightClickToggleInMenu(cmd_id: u32) -> bool {
    cmd_id != 0
        && cmd_id != u32::MAX
        && cmd_id != CMD_ABOUT
        && cmd_id != CMD_EXIT_APP
        && cmd_id != CMD_SHOW_HIDE_WINDOW
        && cmd_id != CMD_NO_DEVICES
        && cmd_id != CMD_HIDE_TASKBAR_TOGGLE
        && cmd_id != CMD_PROFILE_LAUNCH_MSTR
        && cmd_id != CMD_PROFILE_LAUNCH_MIC
        && cmd_id != CMD_PROFILE_LAUNCH_AUX1
        && cmd_id != CMD_PROFILE_LAUNCH_AUX2
}

pub fn HandleMenuRightClick(hwnd: HWND, state_ptr: *mut AppState, wparam: WPARAM, lparam: LPARAM) {
    let session_ptr: *const ActiveMenuSession = unsafe { (*state_ptr).active_menu };
    let h_menu:      HMENU                    = lparam as HMENU;
    let item_pos:    u32                      = wparam as u32;

    if session_ptr.is_null() || h_menu.is_null() {
        return;
    }

    let item_state: u32 = unsafe { GetMenuState(h_menu, item_pos, MF_BYPOSITION) };
    if item_state == u32::MAX
        || (item_state & (MF_GRAYED | MF_DISABLED | MF_SEPARATOR | MF_POPUP)) != 0
    {
        return;
    }

    let cmd_id: u32 = unsafe { GetMenuItemID(h_menu, item_pos as i32) };
    if !CanRightClickToggleInMenu(cmd_id) {
        return;
    }

    HideMenuHelp(unsafe { &mut (*state_ptr).menu_help });
    let session: &ActiveMenuSession = unsafe { &*session_ptr };
    DispatchMenuCommand(hwnd, state_ptr, cmd_id, &session.playback, &session.record);
    SyncOpenMenuVisuals(unsafe { &*state_ptr }, session);
}

fn HandleStudioDspCommand(hwnd: HWND, state: &mut AppState, cmd_id: u32) -> bool {
    match cmd_id {
        CMD_TRIM_NEG12 => ApplyInputTrim(hwnd, state, TrimPreset::Neg12Db),
        CMD_TRIM_NEG9  => ApplyInputTrim(hwnd, state, TrimPreset::Neg9Db),
        CMD_TRIM_NEG6  => ApplyInputTrim(hwnd, state, TrimPreset::Neg6Db),
        CMD_TRIM_NEG3  => ApplyInputTrim(hwnd, state, TrimPreset::Neg3Db),
        CMD_TRIM_ZERO  => ApplyInputTrim(hwnd, state, TrimPreset::ZeroDb),
        CMD_TRIM_POS3  => ApplyInputTrim(hwnd, state, TrimPreset::Pos3Db),
        CMD_TRIM_POS6  => ApplyInputTrim(hwnd, state, TrimPreset::Pos6Db),
        CMD_TRIM_POS9  => ApplyInputTrim(hwnd, state, TrimPreset::Pos9Db),
        CMD_TRIM_POS12 => ApplyInputTrim(hwnd, state, TrimPreset::Pos12Db),
        CMD_STUDIO_MS_TOGGLE => {
            state.is_mid_side = !state.is_mid_side;
            ApplyStudioDspChange(hwnd, state, true);
        }
        CMD_STUDIO_TP_TOGGLE => {
            state.ballistics.use_true_peak = !state.ballistics.use_true_peak;
            ApplyStudioDspChange(hwnd, state, false);
        }
        CMD_STUDIO_LED_TOGGLE => {
            state.ballistics.show_clip_led = !state.ballistics.show_clip_led;
            ApplyStudioDspChange(hwnd, state, false);
        }
        CMD_STUDIO_GHOST_TOGGLE => {
            state.ballistics.show_ghost = !state.ballistics.show_ghost;
            ApplyStudioDspChange(hwnd, state, false);
        }
        CMD_STUDIO_PHASE_TOGGLE => {
            state.ballistics.show_phase_strip = !state.ballistics.show_phase_strip;
            ApplyStudioDspChange(hwnd, state, false);
        }
        CMD_NUMERIC_READOUT => {
            state.ballistics.show_numeric = !state.ballistics.show_numeric;
            ApplyStudioDspChange(hwnd, state, false);
        }
        CMD_STUDIO_LED_HYBRID => {
            state.ballistics.led_source = LedSourceMode::Hybrid;
            ResetStudioLatches(hwnd, state);
        }
        CMD_STUDIO_LED_REDLINE => {
            state.ballistics.led_source = LedSourceMode::Redline;
            ResetStudioLatches(hwnd, state);
        }
        CMD_STUDIO_LED_DIGITAL => {
            state.ballistics.led_source = LedSourceMode::DigitalClip;
            ResetStudioLatches(hwnd, state);
        }
        CMD_CLIP_THRESH_STD => {
            state.ballistics.clip_thresh = ClipThresholdPreset::Standard;
            ResetStudioLatches(hwnd, state);
        }
        CMD_CLIP_THRESH_DAC => {
            state.ballistics.clip_thresh = ClipThresholdPreset::DacSafe;
            ResetStudioLatches(hwnd, state);
        }
        CMD_STUDIO_MODE_STD => {
            state.ballistics.meter_mode = MeterMode::Standard;
            ApplyStudioDspChange(hwnd, state, true);
        }
        CMD_STUDIO_MODE_LUFS_M => {
            state.ballistics.meter_mode = MeterMode::LufsMomentary;
            ApplyStudioDspChange(hwnd, state, true);
        }
        CMD_STUDIO_MODE_LUFS_S => {
            state.ballistics.meter_mode = MeterMode::LufsShortTerm;
            ApplyStudioDspChange(hwnd, state, true);
        }
        CMD_STUDIO_RESET_LATCHES => {
            ResetStudioLatches(hwnd, state);
            return true;
        }
        _ => return false,
    }

    SaveSettings(hwnd, state);
    true
}

fn HandleDesktopCommand(hwnd: HWND, state: &mut AppState, cmd_id: u32) -> bool {
    match cmd_id {
        CMD_SHOW_HIDE_WINDOW => {
            ToggleWindowVisibilityFromTray(hwnd, state);
            return true;
        }
        CMD_EXIT_APP => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
            return true;
        }
        CMD_START_WITH_WINDOWS => {
            let currently_on: bool = IsStartWithWindowsEnabled(&state.profile);
            let _                  = SetStartWithWindows(&state.profile, !currently_on);
            return true;
        }
        CMD_PROFILE_LAUNCH_MSTR => {
            LaunchProfileInstance("master");
            return true;
        }
        CMD_PROFILE_LAUNCH_MIC => {
            LaunchProfileInstance("mic");
            return true;
        }
        CMD_PROFILE_LAUNCH_AUX1 => {
            LaunchProfileInstance("aux1");
            return true;
        }
        CMD_PROFILE_LAUNCH_AUX2 => {
            LaunchProfileInstance("aux2");
            return true;
        }
        CMD_IDLE_DIM_TOGGLE     => ToggleIdleDim(hwnd, state),
        CMD_TRAY_ICON_TOGGLE    => ToggleTrayIcon(hwnd, state),
        CMD_MIN_TO_TRAY_TOGGLE  => ToggleMinimizeToTray(state),
        CMD_HIDE_TASKBAR_TOGGLE => ToggleHideTaskbar(hwnd, state),
        CMD_CLICK_THROUGH       => ToggleClickThrough(hwnd, state),
        CMD_ALWAYS_ON_TOP       => ToggleAlwaysOnTop(hwnd, state),
        CMD_BORDERLESS          => ToggleBorderless(hwnd, state),
        CMD_LAYOUT_HORIZ        => ApplyLayoutMode(hwnd, state, LayoutMode::HorizontalStereo),
        CMD_LAYOUT_VERT         => ApplyLayoutMode(hwnd, state, LayoutMode::VerticalStack),
        CMD_LAYOUT_MONO         => ApplyLayoutMode(hwnd, state, LayoutMode::SingleMono),
        CMD_LAYOUT_DUAL_SINGLE  => ApplyLayoutMode(hwnd, state, LayoutMode::SingleDualNeedle),
        _                       => return false,
    }

    SaveSettings(hwnd, state);
    true
}

fn DispatchMenuCommand(
    hwnd:      HWND,
    state_ptr: *mut AppState,
    cmd_id:    u32,
    playback:  &EndpointList,
    record:    &EndpointList,
) {
    if cmd_id == CMD_ABOUT {
        ShowAboutDialog(hwnd, state_ptr);
        return;
    }

    let state: &mut AppState = unsafe { &mut *state_ptr };

    if HandleStudioDspCommand(hwnd, state, cmd_id) || HandleDesktopCommand(hwnd, state, cmd_id) {
        return;
    }

    if cmd_id == CMD_FOLLOW_DEFAULT {
        EnableFollowDefaultPlayback(hwnd, state);
        SaveSettings(hwnd, state);
        return;
    }

    if cmd_id >= CMD_PLAYBACK_BASE && cmd_id < CMD_PLAYBACK_BASE + (MAX_AUDIO_DEVICES as u32) {
        let idx: usize = (cmd_id - CMD_PLAYBACK_BASE) as usize;
        if idx < playback.count {
            state.follow_default_playback = false;
            SelectAudioEndpoint(hwnd, state, playback.items[idx]);
            SaveSettings(hwnd, state);
        }
        return;
    }

    if cmd_id >= CMD_RECORD_BASE && cmd_id < CMD_RECORD_BASE + (MAX_AUDIO_DEVICES as u32) {
        let idx: usize = (cmd_id - CMD_RECORD_BASE) as usize;
        if idx < record.count {
            state.follow_default_playback = false;
            SelectAudioEndpoint(hwnd, state, record.items[idx]);
            SaveSettings(hwnd, state);
        }
        return;
    }

    match cmd_id {
        CMD_SCALE_CLASSIC    => ApplyScaleRange(hwnd, state, ScaleRange::ClassicVu),
        CMD_SCALE_EXTENDED   => ApplyScaleRange(hwnd, state, ScaleRange::ExtendedStudio),
        CMD_SCALE_DIN        => ApplyScaleRange(hwnd, state, ScaleRange::DinBroadcast),
        CMD_MODE_VU          => state.ballistics.mode      = BallisticsMode::AnsiVu,
        CMD_MODE_PPM         => state.ballistics.mode      = BallisticsMode::BroadcastPpm,
        CMD_MODE_FAST        => state.ballistics.mode      = BallisticsMode::FastPeak,
        CMD_DET_DIRECT       => state.ballistics.detector  = DetectorMode::DirectRms,
        CMD_DET_SMOOTH       => state.ballistics.detector  = DetectorMode::SmoothedRms,
        CMD_DET_PEAK_MATCHED => state.ballistics.detector  = DetectorMode::PeakMatched,
        CMD_REF_NEG18        => state.ballistics.reference = ReferenceLevel::Neg18Dbfs,
        CMD_REF_NEG14        => state.ballistics.reference = ReferenceLevel::Neg14Dbfs,
        CMD_REF_NEG12        => state.ballistics.reference = ReferenceLevel::Neg12Dbfs,
        CMD_REF_NEG6         => state.ballistics.reference = ReferenceLevel::Neg6Dbfs,
        CMD_RESET_DAILY_CAL  => {
            state.ballistics.mode          = BallisticsMode::BroadcastPpm;
            state.ballistics.detector      = DetectorMode::PeakMatched;
            state.ballistics.reference     = ReferenceLevel::Neg14Dbfs;
            state.ballistics.scale_range   = ScaleRange::ExtendedStudio;
            state.ballistics.meter_mode    = MeterMode::Standard;
            state.ballistics.use_true_peak = true;
            state.ballistics.show_clip_led = true;
            state.ballistics.show_ghost    = true;
            state.ballistics.led_source    = LedSourceMode::DigitalClip;
            state.ballistics.clip_thresh   = ClipThresholdPreset::DacSafe;
            ApplyStudioDspChange(hwnd, state, true);
        }
        CMD_THEME_IVORY      => ApplyDialTheme(hwnd, state, DialTheme::VintageIvory),
        CMD_THEME_AMBER      => ApplyDialTheme(hwnd, state, DialTheme::WarmAmber),
        CMD_THEME_DARK       => ApplyDialTheme(hwnd, state, DialTheme::DarkBroadcast),
        CMD_OPACITY_100      => ApplyOpacity(hwnd, state, OpacityPreset::Opaque100),
        CMD_OPACITY_85       => ApplyOpacity(hwnd, state, OpacityPreset::Alpha85),
        CMD_OPACITY_70       => ApplyOpacity(hwnd, state, OpacityPreset::Alpha70),
        CMD_SIZE_SMALL       => ApplyMeterSize(hwnd, state, 0),
        CMD_SIZE_MEDIUM      => ApplyMeterSize(hwnd, state, 1),
        CMD_SIZE_LARGE       => ApplyMeterSize(hwnd, state, 2),
        CMD_SIZE_XLARGE      => ApplyMeterSize(hwnd, state, 3),
        _                    => return,
    }

    SaveSettings(hwnd, state);
}

pub fn ShowSettingsMenu(
    hwnd:      HWND,
    state_ptr: *mut AppState,
    x_px:      i32,
    y_px:      i32,
    from_tray: bool,
) {
    let playback: EndpointList = EnumerateEndpoints(true);
    let record:   EndpointList = EnumerateEndpoints(false);

    let (
        h_root, h_play, h_rec, h_ball, h_scale, h_studio, h_trim, h_desk, h_prof, h_appear,
        h_layout, h_size, is_vis, is_borderless, is_ct, hk_label,
    ): (
        HMENU, HMENU, HMENU, HMENU, HMENU, HMENU, HMENU, HMENU, HMENU, HMENU, HMENU, HMENU, bool,
        bool, bool, &'static str,
    ) = {
        let state:      &AppState                  = unsafe { &*state_ptr };
        let active_ref: Option<&AudioEndpointInfo> = state.audio.active_endpoint.as_ref();
        let (hb, hsc):  (HMENU, HMENU)             = BuildBallisticsSubmenu(state);
        let (hs, htr):  (HMENU, HMENU)             = BuildStudioDspSubmenu(state);
        let (hd, hpr):  (HMENU, HMENU)             = BuildDesktopSubmenu(state);
        (
            unsafe { CreatePopupMenu() },
            BuildDeviceSubmenu(&playback, CMD_PLAYBACK_BASE, active_ref, true, state.follow_default_playback),
            BuildDeviceSubmenu(&record, CMD_RECORD_BASE, active_ref, false, false),
            hb,
            hsc,
            hs,
            htr,
            hd,
            hpr,
            BuildAppearanceSubmenu(state),
            BuildLayoutSubmenu(state.layout_mode),
            BuildSizeSubmenu(state.layout_mode, state.active_size_idx),
            state.is_window_visible,
            state.is_borderless,
            state.is_click_through,
            state.hotkey_label,
        )
    };

    if h_root.is_null() || h_play.is_null() || h_rec.is_null() || h_ball.is_null()
        || h_studio.is_null() || h_desk.is_null() || h_appear.is_null() || h_layout.is_null() || h_size.is_null()
    {
        unsafe {
            if !h_root.is_null()   { let _ = DestroyMenu(h_root); }
            if !h_play.is_null()   { let _ = DestroyMenu(h_play); }
            if !h_rec.is_null()    { let _ = DestroyMenu(h_rec); }
            if !h_ball.is_null()   { let _ = DestroyMenu(h_ball); }
            if !h_studio.is_null() { let _ = DestroyMenu(h_studio); }
            if !h_desk.is_null()   { let _ = DestroyMenu(h_desk); }
            if !h_appear.is_null() { let _ = DestroyMenu(h_appear); }
            if !h_layout.is_null() { let _ = DestroyMenu(h_layout); }
            if !h_size.is_null()   { let _ = DestroyMenu(h_size); }
        }
        return;
    }

    unsafe {
        if from_tray && is_ct {
            let mut unlock_buf: [u16; 64]       = [0u16; 64];
            let mut writer:     StackWideWriter = StackWideWriter::New(&mut unlock_buf);
            let _                               = write(&mut writer, format_args!("Disable Click-Through ({})", hk_label));
            let _ = AppendMenuW(h_root, MF_STRING, CMD_CLICK_THROUGH as usize, unlock_buf.as_ptr());
            let _ = AppendMenuW(h_root, MF_SEPARATOR, 0, null());
        }

        if from_tray {
            let label_ptr: *const u16 = if is_vis { wide_ptr!("Hide Meter") } else { wide_ptr!("Show Meter") };
            let _ = AppendMenuW(h_root, MF_STRING, CMD_SHOW_HIDE_WINDOW as usize, label_ptr);
            let _ = AppendMenuW(h_root, MF_SEPARATOR, 0, null());
        }

        let _ = AppendMenuW(h_root, MF_STRING,            CMD_ABOUT as usize,  wide_ptr!("About VUMeter"));
        let _ = AppendMenuW(h_root, MF_SEPARATOR,         0,                   null());
        let _ = AppendMenuW(h_root, MF_POPUP | MF_STRING, h_play as usize,     wide_ptr!("Playback Devices"));
        let _ = AppendMenuW(h_root, MF_POPUP | MF_STRING, h_rec as usize,      wide_ptr!("Recording Devices"));
        let _ = AppendMenuW(h_root, MF_SEPARATOR,         0,                   null());
        let _ = AppendMenuW(h_root, MF_POPUP | MF_STRING, h_ball as usize,     wide_ptr!("Ballistics && Calibration"));
        let _ = AppendMenuW(h_root, MF_POPUP | MF_STRING, h_studio as usize,   wide_ptr!("Studio DSP"));
        let _ = AppendMenuW(h_root, MF_POPUP | MF_STRING, h_desk as usize,     wide_ptr!("Desktop && Tray"));
        let _ = AppendMenuW(h_root, MF_POPUP | MF_STRING, h_appear as usize,   wide_ptr!("Appearance && Theme"));
        let _ = AppendMenuW(h_root, MF_POPUP | MF_STRING, h_layout as usize,   wide_ptr!("Meter Layout"));
        let _ = AppendMenuW(h_root, MF_POPUP | MF_STRING, h_size as usize,     wide_ptr!("Meter Size"));

        if from_tray || is_borderless {
            let _ = AppendMenuW(h_root, MF_SEPARATOR, 0, null());
            let _ = AppendMenuW(h_root, MF_STRING, CMD_EXIT_APP as usize, wide_ptr!("Exit VUMeter"));
        }

        let session: ActiveMenuSession = ActiveMenuSession {
            h_play,
            h_rec,
            h_ball,
            h_scale,
            h_studio,
            h_trim,
            h_desk,
            h_prof,
            h_appear,
            h_layout,
            h_size,
            playback,
            record,
        };

        (*state_ptr).active_menu = &session as *const ActiveMenuSession;

        let _fg: BOOL = SetForegroundWindow(hwnd);
        let cmd: i32  = TrackPopupMenu(h_root, TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD, x_px, y_px, 0, hwnd, null());

        (*state_ptr).active_menu = null_mut();
        HideMenuHelp(&mut (*state_ptr).menu_help);

        let _pm: BOOL = PostMessageW(hwnd, WM_NULL, 0, 0);
        let _dl: BOOL = DestroyMenu(h_root);

        if cmd > 0 {
            DispatchMenuCommand(hwnd, state_ptr, cmd as u32, &session.playback, &session.record);
        }
    }
}