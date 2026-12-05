use core::fmt::{self, Write};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_APP, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

pub const MAX_CANVAS_WIDTH_PX:  u32 = 1280;
pub const MAX_CANVAS_HEIGHT_PX: u32 = 960;

pub const WINDOW_STYLE_FRAMED:     u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_THICKFRAME;
pub const WINDOW_STYLE_BORDERLESS: u32 = WS_POPUP;
pub const WINDOW_EX_STYLE:         u32 = 0;

pub const WM_APP_AUDIO_WAKE:             u32 = WM_APP + 1;
pub const WM_APP_DEFAULT_DEVICE_CHANGED: u32 = WM_APP + 2;
pub const WM_APP_TRAY_ICON:              u32 = WM_APP + 3;
pub const TRAY_ICON_ID:                  u32 = 1;
pub const HOTKEY_CLICKTHROUGH_ID:        i32 = 1;
pub const MODAL_TIMER_ID: usize    = 1;
pub const MODAL_TIMER_MS: u32      = 10;
pub const CMD_FOLLOW_DEFAULT:            u32 = 1099;
pub const CMD_RESET_DAILY_CAL:           u32 = 1650;
pub const CMD_SHOW_HIDE_WINDOW:    u32 = 3010;
pub const CMD_TRAY_ICON_TOGGLE:    u32 = 3011;
pub const CMD_MIN_TO_TRAY_TOGGLE:  u32 = 3012;
pub const CMD_HIDE_TASKBAR_TOGGLE: u32 = 3013;
pub const CMD_CLICK_THROUGH:       u32 = 3014;
pub const CMD_START_WITH_WINDOWS:  u32 = 3015;
pub const CMD_NUMERIC_READOUT:     u32 = 3016;
pub const CMD_EXIT_APP:            u32 = 3099;

pub const MAX_AUDIO_DEVICES: usize = 24;
pub const DEVICE_NAME_CAP:   usize = 96;
pub const DEVICE_ID_CAP:     usize = 128;

pub const CMD_ABOUT:            u32 = 1001;
pub const CMD_PLAYBACK_BASE:    u32 = 1100;
pub const CMD_RECORD_BASE:      u32 = 1200;
pub const CMD_MODE_VU:          u32 = 1500;
pub const CMD_MODE_PPM:         u32 = 1501;
pub const CMD_MODE_FAST:        u32 = 1502;
pub const CMD_DET_DIRECT:       u32 = 1550;
pub const CMD_DET_SMOOTH:       u32 = 1551;
pub const CMD_DET_PEAK_MATCHED: u32 = 1552;
pub const CMD_REF_NEG18:        u32 = 1600;
pub const CMD_REF_NEG14:        u32 = 1601;
pub const CMD_REF_NEG12:        u32 = 1602;
pub const CMD_REF_NEG6:         u32 = 1603;
pub const CMD_THEME_IVORY:      u32 = 1700;
pub const CMD_THEME_AMBER:      u32 = 1701;
pub const CMD_THEME_DARK:       u32 = 1702;
pub const CMD_OPACITY_100:      u32 = 1800;
pub const CMD_OPACITY_85:       u32 = 1801;
pub const CMD_OPACITY_70:       u32 = 1802;
pub const CMD_STUDIO_MS_TOGGLE:     u32 = 1900;
pub const CMD_STUDIO_TP_TOGGLE:     u32 = 1901;
pub const CMD_STUDIO_LED_TOGGLE:    u32 = 1902;
pub const CMD_STUDIO_GHOST_TOGGLE:  u32 = 1903;
pub const CMD_STUDIO_PHASE_TOGGLE:  u32 = 1904;
pub const CMD_STUDIO_MODE_STD:      u32 = 1910;
pub const CMD_STUDIO_MODE_LUFS_M:   u32 = 1911;
pub const CMD_STUDIO_MODE_LUFS_S:   u32 = 1912;
pub const CMD_STUDIO_LED_HYBRID:    u32 = 1915;
pub const CMD_STUDIO_LED_REDLINE:   u32 = 1916;
pub const CMD_STUDIO_LED_DIGITAL:   u32 = 1917;
pub const CMD_STUDIO_RESET_LATCHES: u32 = 1920;
pub const CMD_SIZE_SMALL:       u32 = 2000;
pub const CMD_SIZE_MEDIUM:      u32 = 2001;
pub const CMD_SIZE_LARGE:       u32 = 2002;
pub const CMD_SIZE_XLARGE:      u32 = 2003;
pub const CMD_ALWAYS_ON_TOP:    u32 = 3001;
pub const CMD_BORDERLESS:       u32 = 3002;
pub const CMD_NO_DEVICES:       u32 = 9001;

pub const DEFAULT_SIZE_IDX: usize = 1;

pub const EPSILON_F32:        f32 = 1.0e-6;
pub const ARC_HALF_SWEEP_RAD: f32 = 0.802_851_5;
pub const ZERO_VU_NORM:       f32 = 0.715;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    HorizontalStereo = 0,
    VerticalStack    = 1,
    SingleMono       = 2,
    SingleDualNeedle = 3,
}

pub const CMD_LAYOUT_HORIZ:       u32 = 3020;
pub const CMD_LAYOUT_VERT:        u32 = 3021;
pub const CMD_LAYOUT_MONO:        u32 = 3022;
pub const CMD_LAYOUT_DUAL_SINGLE: u32 = 3023;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DialTheme {
    VintageIvory  = 0,
    WarmAmber     = 1,
    DarkBroadcast = 2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OpacityPreset {
    Opaque100 = 0,
    Alpha85   = 1,
    Alpha70   = 2,
}

pub struct DialPalette {
    pub chassis_rgb:     u32,
    pub bezel_rim_rgb:   u32,
    pub bezel_dark_rgb:  u32,
    pub dial_center_rgb: u32,
    pub dial_edge_rgb:   u32,
    pub shadow_rgb:      u32,
    pub ink_rgb:         u32,
    pub red_rgb:         u32,
    pub needle_rgb:      u32,
    pub text_ink_bgr:    u32,
    pub text_muted_bgr:  u32,
    pub shadow_opacity:  f32,
}

pub fn ResolveDialPalette(theme: DialTheme) -> DialPalette {
    match theme {
        DialTheme::VintageIvory => DialPalette {
            chassis_rgb:     0x00060608,
            bezel_rim_rgb:   0x007C8086,
            bezel_dark_rgb:  0x001D1F22,
            dial_center_rgb: 0x00F6F4EA,
            dial_edge_rgb:   0x00DFDDD2,
            shadow_rgb:      0x0016181A,
            ink_rgb:         0x0024262A,
            red_rgb:         0x00C63228,
            needle_rgb:      0x00141618,
            text_ink_bgr:    ColorRefBgr(0x24, 0x26, 0x2A),
            text_muted_bgr:  ColorRefBgr(0x48, 0x4A, 0x4E),
            shadow_opacity:  0.24,
        },
        DialTheme::WarmAmber => DialPalette {
            chassis_rgb:     0x00070605,
            bezel_rim_rgb:   0x00786D5E,
            bezel_dark_rgb:  0x001E1914,
            dial_center_rgb: 0x00F6CE7E,
            dial_edge_rgb:   0x00B87A2A,
            shadow_rgb:      0x00241508,
            ink_rgb:         0x0026170A,
            red_rgb:         0x00B82218,
            needle_rgb:      0x00180F08,
            text_ink_bgr:    ColorRefBgr(0x26, 0x17, 0x0A),
            text_muted_bgr:  ColorRefBgr(0x4A, 0x30, 0x16),
            shadow_opacity:  0.28,
        },
        DialTheme::DarkBroadcast => DialPalette {
            chassis_rgb:     0x00050608,
            bezel_rim_rgb:   0x005A606A,
            bezel_dark_rgb:  0x0012151A,
            dial_center_rgb: 0x00242930,
            dial_edge_rgb:   0x0013161B,
            shadow_rgb:      0x00040507,
            ink_rgb:         0x00D8DEE6,
            red_rgb:         0x00E84335,
            needle_rgb:      0x00F2F4F8,
            text_ink_bgr:    ColorRefBgr(0xDC, 0xE2, 0xEA),
            text_muted_bgr:  ColorRefBgr(0x90, 0x98, 0xA4),
            shadow_opacity:  0.42,
        },
    }
}

pub fn OpacityAlphaByte(preset: OpacityPreset) -> u8 {
    match preset {
        OpacityPreset::Opaque100 => 255,
        OpacityPreset::Alpha85   => 217,
        OpacityPreset::Alpha70   => 178,
    }
}

pub struct SizePreset {
    pub width_px:  u32,
    pub height_px: u32,
}

pub const SIZE_PRESETS: [SizePreset; 4] = [
    SizePreset { width_px: 400, height_px: 150 },
    SizePreset { width_px: 560, height_px: 210 },
    SizePreset { width_px: 720, height_px: 270 },
    SizePreset { width_px: 880, height_px: 330 },
];

pub struct MajorTick {
    pub norm_pos:  f32,
    pub ratio_lin: f32,
    pub label:     &'static str,
    pub is_red:    bool,
}

pub struct MinorTick {
    pub norm_pos: f32,
    pub is_red:   bool,
}

pub const MAJOR_TICKS: [MajorTick; 11] = [
    MajorTick { norm_pos: 0.000, ratio_lin: 0.1000, label: "-20", is_red: false },
    MajorTick { norm_pos: 0.130, ratio_lin: 0.3162, label: "-10", is_red: false },
    MajorTick { norm_pos: 0.230, ratio_lin: 0.4467, label: "-7",  is_red: false },
    MajorTick { norm_pos: 0.320, ratio_lin: 0.5623, label: "-5",  is_red: false },
    MajorTick { norm_pos: 0.445, ratio_lin: 0.7079, label: "-3",  is_red: false },
    MajorTick { norm_pos: 0.535, ratio_lin: 0.7943, label: "-2",  is_red: false },
    MajorTick { norm_pos: 0.625, ratio_lin: 0.8913, label: "-1",  is_red: false },
    MajorTick { norm_pos: 0.715, ratio_lin: 1.0000, label: "0",   is_red: false },
    MajorTick { norm_pos: 0.810, ratio_lin: 1.1220, label: "+1",  is_red: true  },
    MajorTick { norm_pos: 0.905, ratio_lin: 1.2589, label: "+2",  is_red: true  },
    MajorTick { norm_pos: 1.000, ratio_lin: 1.4125, label: "+3",  is_red: true  },
];

pub const MINOR_TICKS: [MinorTick; 9] = [
    MinorTick { norm_pos: 0.180, is_red: false },
    MinorTick { norm_pos: 0.275, is_red: false },
    MinorTick { norm_pos: 0.382, is_red: false },
    MinorTick { norm_pos: 0.490, is_red: false },
    MinorTick { norm_pos: 0.580, is_red: false },
    MinorTick { norm_pos: 0.670, is_red: false },
    MinorTick { norm_pos: 0.762, is_red: true  },
    MinorTick { norm_pos: 0.858, is_red: true  },
    MinorTick { norm_pos: 0.952, is_red: true  },
];

pub struct StackWideWriter<'a> {
    buf: &'a mut [u16],
    len: usize,
}

impl<'a> StackWideWriter<'a> {
    pub fn New(buf: &'a mut [u16]) -> Self {
        if !buf.is_empty() {
            buf[0] = 0;
        }
        Self { buf, len: 0 }
    }

    pub fn PushWideSlice(&mut self, wide_src: &[u16]) {
        let cap: usize = self.buf.len().saturating_sub(1);
        for &unit in wide_src.iter() {
            if unit == 0 || self.len >= cap {
                break;
            }
            self.buf[self.len] = unit;
            self.len += 1;
        }
        if !self.buf.is_empty() {
            self.buf[self.len] = 0;
        }
    }
}

impl<'a> Write for StackWideWriter<'a> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let cap: usize = self.buf.len().saturating_sub(1);
        for unit in text.encode_utf16() {
            if self.len >= cap {
                break;
            }
            self.buf[self.len] = unit;
            self.len += 1;
        }
        if !self.buf.is_empty() {
            self.buf[self.len] = 0;
        }
        Ok(())
    }
}

pub const fn ColorRefBgr(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub const fn EncodeWide<const N: usize>(src_ascii: &str) -> [u16; N] {
    let     bytes: &[u8]    = src_ascii.as_bytes();
    let mut out:   [u16; N] = [0u16; N];
    let mut idx:   usize    = 0;

    while idx < bytes.len() && idx + 1 < N {
        out[idx] = bytes[idx] as u16;
        idx += 1;
    }

    out
}

pub fn EncodeAsciiToStackWide(src_ascii: &str, out_buf: &mut [u16]) -> usize {
    let     bytes: &[u8] = src_ascii.as_bytes();
    let     limit: usize = bytes.len().min(out_buf.len());
    let mut idx:   usize = 0;

    while idx < limit {
        out_buf[idx] = bytes[idx] as u16;
        idx += 1;
    }

    limit
}

macro_rules! wide_ptr {
    ($text:expr) => {{
        const  WIDE_LEN: usize           = $text.len() + 1;
        static WIDE_BUF: [u16; WIDE_LEN] = crate::config::EncodeWide::<WIDE_LEN>($text);
        WIDE_BUF.as_ptr()
    }};
}