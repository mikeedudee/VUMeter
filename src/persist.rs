use core::fmt::write;
use core::ptr::null_mut;

use windows_sys::Win32::Foundation::{BOOL, FALSE, HWND, RECT};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::WindowsProgramming::{
    GetPrivateProfileIntW, GetPrivateProfileStringW, WritePrivateProfileStringW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetSystemMetrics, GetWindowRect, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::ballistics::{
    BallisticsMode, ClipThresholdPreset, DetectorMode, LedSourceMode, MeterMode, ReferenceLevel,
};
use crate::config::{
    DEFAULT_SIZE_IDX, DEVICE_ID_CAP, DialTheme, LayoutMode, OpacityPreset, SIZE_PRESETS,
    StackWideWriter,
};
use crate::geometry::LayoutMinMaxClient;
use crate::profile::{ActiveProfile, TrimPreset, TrimPresetFromIni};
use crate::scale::{ScaleRange, ScaleRangeFromIni};
use crate::state::AppState;

const INI_PATH_CAP:       usize = 320;
const INI_CONFIG_VERSION: i32   = 7;

pub struct SavedSettings {
    pub has_pos:                 bool,
    pub pos_x_px:                i32,
    pub pos_y_px:                i32,
    pub client_w_px:             u32,
    pub client_h_px:             u32,
    pub layout_mode:             LayoutMode,
    pub is_always_on_top:        bool,
    pub is_borderless:           bool,
    pub show_tray_icon:          bool,
    pub minimize_to_tray:        bool,
    pub hide_taskbar:            bool,
    pub show_numeric:            bool,
    pub input_trim:              TrimPreset,
    pub idle_dim_enabled:        bool,
    pub opacity:                 OpacityPreset,
    pub theme:                   DialTheme,
    pub ballistics_mode:         BallisticsMode,
    pub detector_mode:           DetectorMode,
    pub reference_level:         ReferenceLevel,
    pub scale_range:             ScaleRange,
    pub meter_mode:              MeterMode,
    pub led_source:              LedSourceMode,
    pub clip_thresh:             ClipThresholdPreset,
    pub is_mid_side:             bool,
    pub use_true_peak:           bool,
    pub show_clip_led:           bool,
    pub show_ghost:              bool,
    pub show_phase_strip:        bool,
    pub follow_default_playback: bool,
    pub device_id_wide:          [u16; DEVICE_ID_CAP],
    pub device_is_loopback:      bool,
}

fn AppendAscii(dst: &mut [u16; INI_PATH_CAP], pos: &mut usize, ascii: &[u8]) -> bool {
    if *pos + ascii.len() + 1 >= INI_PATH_CAP {
        return false;
    }
    for idx in 0..ascii.len() {
        dst[*pos] = ascii[idx] as u16;
        *pos += 1;
    }
    true
}

fn BuildIniPath(profile: &ActiveProfile, out_buf: &mut [u16; INI_PATH_CAP]) -> bool {
    let raw_len: usize = unsafe {
        GetModuleFileNameW(null_mut(), out_buf.as_mut_ptr(), (INI_PATH_CAP - 48) as u32) as usize
    };
    if raw_len == 0 || raw_len >= INI_PATH_CAP - 48 {
        return false;
    }

    let mut pos: usize = raw_len;
    while pos > 0 {
        if out_buf[pos - 1] == (b'\\' as u16) || out_buf[pos - 1] == (b'/' as u16) {
            break;
        }
        pos -= 1;
    }

    if profile.is_custom {
        if !AppendAscii(out_buf, &mut pos, b"vumeter_") {
            return false;
        }
        if pos + profile.name_len + 6 >= INI_PATH_CAP {
            return false;
        }
        for idx in 0..profile.name_len {
            out_buf[pos] = profile.name_wide[idx];
            pos += 1;
        }
        if !AppendAscii(out_buf, &mut pos, b".ini") {
            return false;
        }
    } else if !AppendAscii(out_buf, &mut pos, b"vumeter.ini") {
        return false;
    }

    out_buf[pos] = 0;
    true
}

fn WriteIniInt(path_ptr: *const u16, key_ptr: *const u16, val: i32) {
    let mut num_buf: [u16; 24]       = [0u16; 24];
    let mut writer:  StackWideWriter = StackWideWriter::New(&mut num_buf);
    let _                            = write(&mut writer, format_args!("{}", val));
    let _ok:         BOOL            = unsafe {
        WritePrivateProfileStringW(wide_ptr!("Settings"), key_ptr, num_buf.as_ptr(), path_ptr)
    };
}

fn ClampPositionToVirtualScreen(pos_x_px: i32, pos_y_px: i32) -> (i32, i32) {
    let vx: i32 = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy: i32 = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw: i32 = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(640);
    let vh: i32 = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(480);

    (pos_x_px.clamp(vx, vx + vw - 120), pos_y_px.clamp(vy, vy + vh - 80))
}

fn LoadCalibrationKeys(sec: *const u16, path_ptr: *const u16, cfg: &mut SavedSettings) {
    unsafe {
        cfg.follow_default_playback = GetPrivateProfileIntW(sec, wide_ptr!("FollowDefault"), 1, path_ptr) != 0;

        cfg.ballistics_mode = match GetPrivateProfileIntW(sec, wide_ptr!("Ballistics"), 1, path_ptr) {
            0 => BallisticsMode::AnsiVu,
            2 => BallisticsMode::FastPeak,
            _ => BallisticsMode::BroadcastPpm,
        };

        cfg.detector_mode = match GetPrivateProfileIntW(sec, wide_ptr!("Detector"), 2, path_ptr) {
            0 => DetectorMode::DirectRms,
            1 => DetectorMode::SmoothedRms,
            _ => DetectorMode::PeakMatched,
        };

        cfg.reference_level = match GetPrivateProfileIntW(sec, wide_ptr!("Reference"), 1, path_ptr) {
            0 => ReferenceLevel::Neg18Dbfs,
            2 => ReferenceLevel::Neg12Dbfs,
            3 => ReferenceLevel::Neg6Dbfs,
            _ => ReferenceLevel::Neg14Dbfs,
        };
    }
}

fn LoadStudioDspKeys(sec: *const u16, path_ptr: *const u16, cfg: &mut SavedSettings) {
    unsafe {
        cfg.is_mid_side      = GetPrivateProfileIntW(sec, wide_ptr!("MidSide"), 0, path_ptr) != 0;
        cfg.use_true_peak    = GetPrivateProfileIntW(sec, wide_ptr!("TruePeak"), 1, path_ptr) != 0;
        cfg.show_clip_led    = GetPrivateProfileIntW(sec, wide_ptr!("ClipLed"), 1, path_ptr) != 0;
        cfg.show_ghost       = GetPrivateProfileIntW(sec, wide_ptr!("GhostNeedle"), 1, path_ptr) != 0;
        cfg.show_phase_strip = GetPrivateProfileIntW(sec, wide_ptr!("PhaseStrip"), 0, path_ptr) != 0;

        cfg.meter_mode = match GetPrivateProfileIntW(sec, wide_ptr!("MeterMode"), 0, path_ptr) {
            1 => MeterMode::LufsMomentary,
            2 => MeterMode::LufsShortTerm,
            _ => MeterMode::Standard,
        };

        cfg.led_source = match GetPrivateProfileIntW(sec, wide_ptr!("LedSource"), 2, path_ptr) {
            0 => LedSourceMode::Hybrid,
            1 => LedSourceMode::Redline,
            _ => LedSourceMode::DigitalClip,
        };

        cfg.clip_thresh = match GetPrivateProfileIntW(sec, wide_ptr!("ClipThresh"), 1, path_ptr) {
            0 => ClipThresholdPreset::Standard,
            _ => ClipThresholdPreset::DacSafe,
        };
    }
}

fn LoadDesktopKeys(sec: *const u16, path_ptr: *const u16, cfg: &mut SavedSettings) {
    unsafe {
        cfg.show_tray_icon   = GetPrivateProfileIntW(sec, wide_ptr!("ShowTrayIcon"), 0, path_ptr) != 0;
        cfg.minimize_to_tray = GetPrivateProfileIntW(sec, wide_ptr!("MinimizeToTray"), 0, path_ptr) != 0;
        cfg.hide_taskbar     = GetPrivateProfileIntW(sec, wide_ptr!("HideTaskbar"), 0, path_ptr) != 0;
        cfg.show_numeric     = GetPrivateProfileIntW(sec, wide_ptr!("NumericReadout"), 0, path_ptr) != 0;

        cfg.layout_mode = match GetPrivateProfileIntW(sec, wide_ptr!("LayoutMode"), 0, path_ptr) {
            1 => LayoutMode::VerticalStack,
            2 => LayoutMode::SingleMono,
            3 => LayoutMode::SingleDualNeedle,
            _ => LayoutMode::HorizontalStereo,
        };
    }
}

fn LoadPolishKeys(sec: *const u16, path_ptr: *const u16, cfg: &mut SavedSettings) {
    unsafe {
        cfg.input_trim       = TrimPresetFromIni(GetPrivateProfileIntW(sec, wide_ptr!("InputTrim"), 4, path_ptr));
        cfg.idle_dim_enabled = GetPrivateProfileIntW(sec, wide_ptr!("IdleDim"), 0, path_ptr) != 0;
    }
}

fn LoadScaleKeys(sec: *const u16, path_ptr: *const u16, cfg: &mut SavedSettings) {
    unsafe {
        cfg.scale_range = ScaleRangeFromIni(GetPrivateProfileIntW(sec, wide_ptr!("ScaleRange"), 1, path_ptr));
    }
}

pub fn LoadSettings(profile: &ActiveProfile) -> SavedSettings {
    let mut path_buf:  [u16; INI_PATH_CAP] = [0u16; INI_PATH_CAP];
    let     default_w: u32                 = SIZE_PRESETS[DEFAULT_SIZE_IDX].width_px;
    let     default_h: u32                 = SIZE_PRESETS[DEFAULT_SIZE_IDX].height_px;

    let mut cfg: SavedSettings = SavedSettings {
        has_pos:                 false,
        pos_x_px:                0,
        pos_y_px:                0,
        client_w_px:             default_w,
        client_h_px:             default_h,
        layout_mode:             LayoutMode::HorizontalStereo,
        is_always_on_top:        false,
        is_borderless:           false,
        show_tray_icon:          false,
        minimize_to_tray:        false,
        hide_taskbar:            false,
        show_numeric:            false,
        input_trim:              TrimPreset::ZeroDb,
        idle_dim_enabled:        false,
        opacity:                 OpacityPreset::Opaque100,
        theme:                   DialTheme::VintageIvory,
        ballistics_mode:         BallisticsMode::BroadcastPpm,
        detector_mode:           DetectorMode::PeakMatched,
        reference_level:         ReferenceLevel::Neg14Dbfs,
        scale_range:             ScaleRange::ExtendedStudio,
        meter_mode:              MeterMode::Standard,
        led_source:              LedSourceMode::DigitalClip,
        clip_thresh:             ClipThresholdPreset::DacSafe,
        is_mid_side:             false,
        use_true_peak:           true,
        show_clip_led:           true,
        show_ghost:              true,
        show_phase_strip:        false,
        follow_default_playback: true,
        device_id_wide:          [0u16; DEVICE_ID_CAP],
        device_is_loopback:      true,
    };

    if !BuildIniPath(profile, &mut path_buf) {
        return cfg;
    }

    let p:   *const u16 = path_buf.as_ptr();
    let sec: *const u16 = wide_ptr!("Settings");

    unsafe {
        cfg.has_pos = GetPrivateProfileIntW(sec, wide_ptr!("HasPos"), 0, p) != 0;
        if cfg.has_pos {
            let raw_x:    i32        = GetPrivateProfileIntW(sec, wide_ptr!("PosX"), 0, p);
            let raw_y:    i32        = GetPrivateProfileIntW(sec, wide_ptr!("PosY"), 0, p);
            let (cx, cy): (i32, i32) = ClampPositionToVirtualScreen(raw_x, raw_y);
            cfg.pos_x_px = cx;
            cfg.pos_y_px = cy;
        }

        cfg.is_always_on_top   = GetPrivateProfileIntW(sec, wide_ptr!("AlwaysOnTop"), 0, p) != 0;
        cfg.is_borderless      = GetPrivateProfileIntW(sec, wide_ptr!("Borderless"), 0, p) != 0;
        cfg.device_is_loopback = GetPrivateProfileIntW(sec, wide_ptr!("DeviceIsLoopback"), 1, p) != 0;

        cfg.opacity = match GetPrivateProfileIntW(sec, wide_ptr!("Opacity"), 0, p) {
            1 => OpacityPreset::Alpha85,
            2 => OpacityPreset::Alpha70,
            _ => OpacityPreset::Opaque100,
        };

        cfg.theme = match GetPrivateProfileIntW(sec, wide_ptr!("Theme"), 0, p) {
            1 => DialTheme::WarmAmber,
            2 => DialTheme::DarkBroadcast,
            _ => DialTheme::VintageIvory,
        };

        let cfg_ver: i32 = GetPrivateProfileIntW(sec, wide_ptr!("ConfigVersion"), 0, p);
        if cfg_ver >= 2 {
            LoadCalibrationKeys(sec, p, &mut cfg);
        }
        if cfg_ver >= 3 {
            LoadStudioDspKeys(sec, p, &mut cfg);
        }
        if cfg_ver >= 4 {
            LoadDesktopKeys(sec, p, &mut cfg);
        }
        if cfg_ver >= 5 {
            LoadPolishKeys(sec, p, &mut cfg);
        }
        if cfg_ver >= 6 {
            LoadScaleKeys(sec, p, &mut cfg);
        }

        let (min_w, min_h, max_w, max_h): (u32, u32, u32, u32) = LayoutMinMaxClient(cfg.layout_mode);
        let raw_w: i32 = GetPrivateProfileIntW(sec, wide_ptr!("ClientW"), default_w as i32, p);
        let raw_h: i32 = GetPrivateProfileIntW(sec, wide_ptr!("ClientH"), default_h as i32, p);
        cfg.client_w_px = raw_w.clamp(min_w as i32, max_w as i32) as u32;
        cfg.client_h_px = raw_h.clamp(min_h as i32, max_h as i32) as u32;

        let _len: u32 = GetPrivateProfileStringW(
            sec,
            wide_ptr!("DeviceId"),
            wide_ptr!(""),
            cfg.device_id_wide.as_mut_ptr(),
            DEVICE_ID_CAP as u32,
            p,
        );
    }

    cfg
}

pub fn SaveSettings(hwnd: HWND, state: &AppState) {
    let mut path_buf: [u16; INI_PATH_CAP] = [0u16; INI_PATH_CAP];
    if !BuildIniPath(&state.profile, &mut path_buf) {
        return;
    }

    let p: *const u16 = path_buf.as_ptr();
    WriteIniInt(p, wide_ptr!("ConfigVersion"), INI_CONFIG_VERSION);

    let mut win_rect: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if !hwnd.is_null() && state.is_window_visible && unsafe { GetWindowRect(hwnd, &mut win_rect) } != FALSE {
        WriteIniInt(p, wide_ptr!("HasPos"), 1);
        WriteIniInt(p, wide_ptr!("PosX"), win_rect.left);
        WriteIniInt(p, wide_ptr!("PosY"), win_rect.top);
    }

    let mut cli_rect: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if !hwnd.is_null() && state.is_window_visible && unsafe { GetClientRect(hwnd, &mut cli_rect) } != FALSE {
        let (min_w, min_h, max_w, max_h): (u32, u32, u32, u32) = LayoutMinMaxClient(state.layout_mode);
        let cw: i32 = (cli_rect.right - cli_rect.left).clamp(min_w as i32, max_w as i32);
        let ch: i32 = (cli_rect.bottom - cli_rect.top).clamp(min_h as i32, max_h as i32);
        WriteIniInt(p, wide_ptr!("ClientW"), cw);
        WriteIniInt(p, wide_ptr!("ClientH"), ch);
    }

    WriteIniInt(p, wide_ptr!("LayoutMode"),     state.layout_mode as i32);
    WriteIniInt(p, wide_ptr!("AlwaysOnTop"),    if state.is_always_on_top { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("Borderless"),     if state.is_borderless { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("ShowTrayIcon"),   if state.show_tray_icon { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("MinimizeToTray"), if state.minimize_to_tray { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("HideTaskbar"),    if state.hide_taskbar { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("ClickThrough"),   0);
    WriteIniInt(p, wide_ptr!("NumericReadout"), if state.ballistics.show_numeric { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("InputTrim"),      state.input_trim as i32);
    WriteIniInt(p, wide_ptr!("IdleDim"),        if state.idle_dim_enabled { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("Opacity"),        state.opacity as i32);
    WriteIniInt(p, wide_ptr!("Theme"),          state.theme as i32);
    WriteIniInt(p, wide_ptr!("Ballistics"),     state.ballistics.mode as i32);
    WriteIniInt(p, wide_ptr!("Detector"),       state.ballistics.detector as i32);
    WriteIniInt(p, wide_ptr!("Reference"),      state.ballistics.reference as i32);
    WriteIniInt(p, wide_ptr!("ScaleRange"),     state.ballistics.scale_range as i32);
    WriteIniInt(p, wide_ptr!("MeterMode"),      state.ballistics.meter_mode as i32);
    WriteIniInt(p, wide_ptr!("LedSource"),      state.ballistics.led_source as i32);
    WriteIniInt(p, wide_ptr!("ClipThresh"),     state.ballistics.clip_thresh as i32);
    WriteIniInt(p, wide_ptr!("MidSide"),        if state.is_mid_side { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("TruePeak"),       if state.ballistics.use_true_peak { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("ClipLed"),        if state.ballistics.show_clip_led { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("GhostNeedle"),    if state.ballistics.show_ghost { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("PhaseStrip"),     if state.ballistics.show_phase_strip { 1 } else { 0 });
    WriteIniInt(p, wide_ptr!("FollowDefault"),  if state.follow_default_playback { 1 } else { 0 });

    if let Some(ep) = &state.audio.active_endpoint {
        let _ok: BOOL = unsafe {
            WritePrivateProfileStringW(wide_ptr!("Settings"), wide_ptr!("DeviceId"), ep.id_wide.as_ptr(), p)
        };
        WriteIniInt(p, wide_ptr!("DeviceIsLoopback"), if ep.is_loopback { 1 } else { 0 });
    }
}