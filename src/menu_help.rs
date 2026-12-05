use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    FALSE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BeginPaint, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_CALCRECT, DT_LEFT, DT_WORDBREAK, DeleteObject, DrawTextW,
    EndPaint, FF_SWISS, FW_NORMAL, FillRect, FrameRect, GetDC, HBRUSH, HDC, HFONT, HGDIOBJ,
    InvalidateRect, OUT_TT_PRECIS, PAINTSTRUCT, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClassNameW,
    GetClientRect, GetCursorPos, GetSystemMetrics, HWND_TOPMOST, KillTimer, RegisterClassExW,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SetTimer, SetWindowPos, ShowWindow,
    WM_ERASEBKGND, WM_NCCREATE, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WindowFromPoint,
};

#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW};

#[cfg(target_pointer_width = "32")]
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongW, SetWindowLongW};

use crate::ballistics::{CMD_CLIP_THRESH_DAC, CMD_CLIP_THRESH_STD};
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
    EncodeAsciiToStackWide, MAX_AUDIO_DEVICES,
};
use crate::profile::{
    CMD_IDLE_DIM_TOGGLE, CMD_PROFILE_LAUNCH_AUX1, CMD_PROFILE_LAUNCH_AUX2, CMD_PROFILE_LAUNCH_MIC,
    CMD_PROFILE_LAUNCH_MSTR, CMD_TRIM_NEG12, CMD_TRIM_NEG3, CMD_TRIM_NEG6, CMD_TRIM_NEG9,
    CMD_TRIM_POS12, CMD_TRIM_POS3, CMD_TRIM_POS6, CMD_TRIM_POS9, CMD_TRIM_ZERO,
};
use crate::scale::{CMD_SCALE_CLASSIC, CMD_SCALE_DIN, CMD_SCALE_EXTENDED};

const HELP_TEXT_CAP:           usize = 256;
const HELP_TIMER_ID:           usize = 1;
const HELP_HOVER_DELAY_MS:     u32   = 900;
const HELP_MAX_TEXT_W_PX:      i32   = 290;
const HELP_PAD_X_PX:           i32   = 9;
const HELP_PAD_Y_PX:           i32   = 6;
const HELP_CURSOR_OFFSET_X_PX: i32   = 16;
const HELP_CURSOR_OFFSET_Y_PX: i32   = 22;
const HELP_BG_BGR:             u32   = 0x0024_1F1C;
const HELP_BORDER_BGR:         u32   = 0x006A_5E54;
const HELP_TEXT_BGR:           u32   = 0x00F5_F0EE;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SubmenuHelpKind {
    PlaybackDevices,
    RecordingDevices,
    BallisticsCalibration,
    StudioDsp,
    DesktopTray,
    AppearanceTheme,
    MeterLayout,
    MeterSize,
    ScaleRange,
    InputTrim,
    MultiInstanceProfiles,
}

pub struct MenuHelpWindow {
    pub hwnd:            HWND,
    pub font:            HFONT,
    pub is_visible:      bool,
    pub timer_armed:     bool,
    pub require_menu_pt: bool,
    pub active_text:     &'static str,
    pub text_buf:        [u16; HELP_TEXT_CAP],
    pub text_len:        usize,
}

pub fn InitMenuHelpWindow() -> MenuHelpWindow {
    MenuHelpWindow {
        hwnd:            null_mut(),
        font:            null_mut(),
        is_visible:      false,
        timer_armed:     false,
        require_menu_pt: false,
        active_text:     "",
        text_buf:        [0u16; HELP_TEXT_CAP],
        text_len:        0,
    }
}

fn SetHelpUserData(hwnd: HWND, ptr: *mut MenuHelpWindow) {
    #[cfg(target_pointer_width = "64")]
    unsafe { let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize); }

    #[cfg(target_pointer_width = "32")]
    unsafe { let _ = SetWindowLongW(hwnd, GWLP_USERDATA, ptr as i32); }
}

fn GetHelpUserData(hwnd: HWND) -> *mut MenuHelpWindow {
    #[cfg(target_pointer_width = "64")]
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MenuHelpWindow }

    #[cfg(target_pointer_width = "32")]
    unsafe { GetWindowLongW(hwnd, GWLP_USERDATA) as *mut MenuHelpWindow }
}

fn IsCursorOverPopupMenu(pt: POINT) -> bool {
    let target_hwnd: HWND = unsafe { WindowFromPoint(pt) };
    if target_hwnd.is_null() {
        return false;
    }

    let mut cls_buf: [u16; 16] = [0u16; 16];
    let     len:     i32       = unsafe { GetClassNameW(target_hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32) };
    len == 6
        && cls_buf[0] == (b'#' as u16)
        && cls_buf[1] == (b'3' as u16)
        && cls_buf[2] == (b'2' as u16)
        && cls_buf[3] == (b'7' as u16)
        && cls_buf[4] == (b'6' as u16)
        && cls_buf[5] == (b'8' as u16)
}

fn DisplayPendingMenuHelp(help: &mut MenuHelpWindow) {
    if help.hwnd.is_null() || help.active_text.is_empty() {
        return;
    }

    let vx:     i32   = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy:     i32   = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw:     i32   = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(640);
    let vh:     i32   = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(480);
    let mut pt: POINT = POINT { x: vx + 24, y: vy + 24 };
    let _             = unsafe { GetCursorPos(&mut pt) };

    if help.require_menu_pt && !IsCursorOverPopupMenu(pt) {
        help.active_text = "";
        return;
    }

    help.text_len = EncodeAsciiToStackWide(help.active_text, &mut help.text_buf);
    if help.text_len == 0 {
        help.active_text = "";
        return;
    }

    let mut calc_rc: RECT = RECT { left: 0, top: 0, right: HELP_MAX_TEXT_W_PX, bottom: 0 };
    let     hdc:     HDC  = unsafe { GetDC(help.hwnd) };
    if !hdc.is_null() {
        unsafe {
            let old_font: HGDIOBJ = if !help.font.is_null() {
                SelectObject(hdc, help.font as HGDIOBJ)
            } else {
                null_mut()
            };
            let _ = DrawTextW(
                hdc,
                help.text_buf.as_ptr(),
                help.text_len as i32,
                &mut calc_rc,
                DT_LEFT | DT_WORDBREAK | DT_CALCRECT,
            );
            if !old_font.is_null() {
                let _ = SelectObject(hdc, old_font);
            }
            let _ = ReleaseDC(help.hwnd, hdc);
        }
    }

    let box_w_px: i32 = (calc_rc.right - calc_rc.left).clamp(140, HELP_MAX_TEXT_W_PX) + (2 * HELP_PAD_X_PX);
    let box_h_px: i32 = (calc_rc.bottom - calc_rc.top).clamp(16, 150) + (2 * HELP_PAD_Y_PX);

    let mut pos_x_px: i32 = pt.x + HELP_CURSOR_OFFSET_X_PX;
    let mut pos_y_px: i32 = pt.y + HELP_CURSOR_OFFSET_Y_PX;

    if pos_y_px + box_h_px > (vy + vh - 6) {
        pos_y_px = pt.y - box_h_px - 10;
    }
    if pos_x_px + box_w_px > (vx + vw - 6) {
        pos_x_px = pt.x - box_w_px - 12;
    }

    let clamped_x_px: i32 = pos_x_px.clamp(vx + 6, (vx + vw - box_w_px - 6).max(vx + 6));
    let clamped_y_px: i32 = pos_y_px.clamp(vy + 6, (vy + vh - box_h_px - 6).max(vy + 6));

    unsafe {
        let _ = SetWindowPos(
            help.hwnd,
            HWND_TOPMOST,
            clamped_x_px,
            clamped_y_px,
            box_w_px,
            box_h_px,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(help.hwnd, null(), FALSE);
    }
    help.is_visible = true;
}

fn PaintMenuHelp(hwnd: HWND, help: &MenuHelpWindow) {
    let mut ps:  PAINTSTRUCT = unsafe { zeroed() };
    let     hdc: HDC         = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }

    let mut rc: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);

        let bg_brush:  HBRUSH = CreateSolidBrush(HELP_BG_BGR);
        let bdr_brush: HBRUSH = CreateSolidBrush(HELP_BORDER_BGR);
        if !bg_brush.is_null() {
            let _ = FillRect(hdc, &rc, bg_brush);
            let _ = DeleteObject(bg_brush as HGDIOBJ);
        }
        if !bdr_brush.is_null() {
            let _ = FrameRect(hdc, &rc, bdr_brush);
            let _ = DeleteObject(bdr_brush as HGDIOBJ);
        }

        if help.text_len > 0 {
            let mut text_rc: RECT = RECT {
                left:   rc.left + HELP_PAD_X_PX,
                top:    rc.top + HELP_PAD_Y_PX,
                right:  rc.right - HELP_PAD_X_PX,
                bottom: rc.bottom - HELP_PAD_Y_PX,
            };
            let old_font: HGDIOBJ = if !help.font.is_null() {
                SelectObject(hdc, help.font as HGDIOBJ)
            } else {
                null_mut()
            };
            let _ = SetBkMode(hdc, TRANSPARENT as i32);
            let _ = SetTextColor(hdc, HELP_TEXT_BGR);
            let _ = DrawTextW(
                hdc,
                help.text_buf.as_ptr(),
                help.text_len as i32,
                &mut text_rc,
                DT_LEFT | DT_WORDBREAK,
            );
            if !old_font.is_null() {
                let _ = SelectObject(hdc, old_font);
            }
        }

        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn MenuHelpWndProc(
    hwnd:   HWND,
    msg:    u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs_ptr: *const CREATESTRUCTW = lparam as *const CREATESTRUCTW;
        if !cs_ptr.is_null() {
            SetHelpUserData(hwnd, (*cs_ptr).lpCreateParams.cast::<MenuHelpWindow>());
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let help_ptr: *mut MenuHelpWindow = GetHelpUserData(hwnd);
    if help_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT      => { PaintMenuHelp(hwnd, &*help_ptr); 0 }
        WM_TIMER      => {
            if wparam == HELP_TIMER_ID {
                let help: &mut MenuHelpWindow = &mut *help_ptr;
                let _                         = KillTimer(hwnd, HELP_TIMER_ID);
                help.timer_armed              = false;
                DisplayPendingMenuHelp(help);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn CreateMenuHelpWindow(help: &mut MenuHelpWindow, _owner_hwnd: HWND) {
    if !help.hwnd.is_null() {
        return;
    }

    let h_instance: HINSTANCE   = unsafe { GetModuleHandleW(null()) };
    let class_name: *const u16  = wide_ptr!("AetherVuMenuHelpClass");
    let cls:        WNDCLASSEXW = WNDCLASSEXW {
        cbSize:        size_of::<WNDCLASSEXW>() as u32,
        style:         0,
        lpfnWndProc:   Some(MenuHelpWndProc),
        cbClsExtra:    0,
        cbWndExtra:    0,
        hInstance:     h_instance,
        hIcon:         null_mut(),
        hCursor:       null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName:  null(),
        lpszClassName: class_name,
        hIconSm:       null_mut(),
    };

    unsafe { let _ = RegisterClassExW(&cls); }

    help.font = unsafe {
        CreateFontW(
            -13,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH as u32) | (FF_SWISS as u32),
            wide_ptr!("Segoe UI"),
        )
    };

    help.hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            class_name,
            wide_ptr!(""),
            WS_POPUP,
            0,
            0,
            240,
            36,
            null_mut(),
            null_mut(),
            h_instance,
            (help as *mut MenuHelpWindow).cast::<c_void>(),
        )
    };
}

pub fn DestroyMenuHelpWindow(help: &mut MenuHelpWindow) {
    HideMenuHelp(help);
    if !help.hwnd.is_null() {
        unsafe { let _ = DestroyWindow(help.hwnd); }
        help.hwnd = null_mut();
    }
    if !help.font.is_null() {
        unsafe { let _ = DeleteObject(help.font as HGDIOBJ); }
        help.font = null_mut();
    }
    help.text_len = 0;
}

pub fn HideMenuHelp(help: &mut MenuHelpWindow) {
    if help.timer_armed && !help.hwnd.is_null() {
        unsafe { let _ = KillTimer(help.hwnd, HELP_TIMER_ID); }
        help.timer_armed = false;
    }
    if help.is_visible && !help.hwnd.is_null() {
        unsafe { let _ = ShowWindow(help.hwnd, SW_HIDE); }
        help.is_visible = false;
    }
    help.active_text = "";
}

pub fn ScheduleMenuHelp(help: &mut MenuHelpWindow, text: &'static str, require_menu_pt: bool) {
    if help.hwnd.is_null() || text.is_empty() {
        HideMenuHelp(help);
        return;
    }

    let same_item: bool = help.active_text.as_ptr() == text.as_ptr()
        && help.active_text.len() == text.len();
    if same_item && (help.timer_armed || help.is_visible) {
        return;
    }

    if help.is_visible {
        unsafe { let _ = ShowWindow(help.hwnd, SW_HIDE); }
        help.is_visible = false;
    }

    help.active_text     = text;
    help.require_menu_pt = require_menu_pt;
    help.timer_armed     = true;
    unsafe {
        let _ = SetTimer(help.hwnd, HELP_TIMER_ID, HELP_HOVER_DELAY_MS, None);
    }
}

pub fn LookupSubmenuHelp(kind: SubmenuHelpKind) -> &'static str {
    match kind {
        SubmenuHelpKind::PlaybackDevices => {
            "Select a Windows playback output to monitor via WASAPI loopback. Right-click any option inside to toggle without closing."
        }
        SubmenuHelpKind::RecordingDevices => {
            "Select a microphone or line-in capture device to meter live input levels directly."
        }
        SubmenuHelpKind::BallisticsCalibration => {
            "Configure dial scale range, needle movement physics, RMS/Peak detector mode, and 0 dB reference calibration."
        }
        SubmenuHelpKind::StudioDsp => {
            "Studio metering tools: software input trim, M/S routing, 4x True Peak, Clip LEDs, Ghost needle, Phase strip, and LUFS."
        }
        SubmenuHelpKind::DesktopTray => {
            "System tray behavior, click-through overlay lock, Always on Top, Windows startup, and multi-instance profile launching."
        }
        SubmenuHelpKind::AppearanceTheme => {
            "Switch dial faceplate themes, window transparency, borderless mode, and warm tungsten idle dimming."
        }
        SubmenuHelpKind::MeterLayout => {
            "Switch bay geometry between Horizontal Stereo, Vertical Stack, Single Mono, and Single Dual-Needle."
        }
        SubmenuHelpKind::MeterSize => {
            "Resize the meter cleanly to aspect-locked presets tailored to your active layout."
        }
        SubmenuHelpKind::ScaleRange => {
            "Choose the dial marking range: Classic VU (-20/+3), Extended Studio (-40/+6), or Broadcast DIN (-50/+5)."
        }
        SubmenuHelpKind::InputTrim => {
            "Apply pre-detector digital gain (-12 to +12 dB) so quiet mics or stems read cleanly without changing Windows volume."
        }
        SubmenuHelpKind::MultiInstanceProfiles => {
            "Launch isolated meter instances with separate .ini files to monitor playback and capture buses simultaneously."
        }
    }
}

pub fn LookupCommandHelp(cmd_id: u32) -> &'static str {
    if cmd_id >= CMD_PLAYBACK_BASE && cmd_id < CMD_PLAYBACK_BASE + (MAX_AUDIO_DEVICES as u32) {
        return "Lock metering to this specific playback output via WASAPI loopback (disables auto-follow). Right-click to switch live.";
    }
    if cmd_id >= CMD_RECORD_BASE && cmd_id < CMD_RECORD_BASE + (MAX_AUDIO_DEVICES as u32) {
        return "Switch meter input to this recording/microphone device. Right-click to switch live without closing.";
    }

    match cmd_id {
        CMD_ABOUT => "Show version, active scale, input trim, profile .ini file, sample rate, and channel format.",
        CMD_SHOW_HIDE_WINDOW => "Show or hide the meter window while keeping audio monitoring active in the tray.",
        CMD_EXIT_APP => "Save current profile settings to disk and close this VUMeter instance.",
        CMD_FOLLOW_DEFAULT => "Automatically follow Windows default playback device whenever you switch headphones or speakers.",
        CMD_NO_DEVICES => "No active Windows audio endpoints were detected for this direction.",

        CMD_SCALE_CLASSIC => "Classic VU (-20 to +3 VU): Vintage analog arc. In Peak-Matched mode, 0 VU = -3 dBFS and +3 = 0 dBFS.",
        CMD_SCALE_EXTENDED => "Extended Studio (-40 to +6 dB): Wide dynamic range. In Peak-Matched mode, 0 dB = -6 dBFS and +6 = 0 dBFS.",
        CMD_SCALE_DIN => "Broadcast DIN 45406 (-50 to +5 dB): Deep noise-floor view. In Peak-Matched mode, 0 dB = -5 dBFS and +5 = 0 dBFS.",

        CMD_MODE_VU => "ANSI C16.5 VU physics: 300 ms rise/fall with authentic underdamped moving-coil overshoot.",
        CMD_MODE_PPM => "Broadcast PPM physics: Fast 10 ms attack and smooth 450 ms release for crisp, readable transient tracking.",
        CMD_MODE_FAST => "Fast Peak physics: Rapid 4 ms attack and 160 ms fallback for catching sharp drum and synth transients.",

        CMD_DET_DIRECT => "Direct RMS (10 ms): Measures instantaneous packet loudness against the chosen 0 Ref level.",
        CMD_DET_SMOOTH => "Smoothed RMS (80 ms): Averages loudness across an 80 ms energy buffer for calmer vocal and mix readings.",
        CMD_DET_PEAK_MATCHED => "Peak-Matched: Pins 0.0 dBFS full-scale digital ceiling directly to the top red stop of the active scale.",

        CMD_REF_NEG18 => "0 Ref -18 dBFS / LUFS: Classic studio recording calibration with 18 dB headroom (active in RMS and LUFS modes).",
        CMD_REF_NEG14 => "0 Ref -14 dBFS / LUFS: Streaming and mastered music reference level (active in RMS and LUFS modes).",
        CMD_REF_NEG12 => "0 Ref -12 dBFS / LUFS: Hot mastered dance/electronic reference level (active in RMS and LUFS modes).",
        CMD_REF_NEG6 => "0 Ref -6 dBFS / LUFS: High-output consumer playback reference level (active in RMS and LUFS modes).",
        CMD_RESET_DAILY_CAL => "Restore recommended anti-distortion defaults: Extended Studio, Broadcast PPM, Peak-Matched, 4x True Peak, and DAC-Safe LEDs.",

        CMD_TRIM_ZERO => "0 dB Unity Bypass: Zero math overhead; audio reaches detectors unmodified.",
        CMD_TRIM_POS3 | CMD_TRIM_POS6 | CMD_TRIM_POS9 | CMD_TRIM_POS12 => {
            "Boost meter input gain before detection to read quiet mics or stems clearly (does not alter speaker output)."
        }
        CMD_TRIM_NEG3 | CMD_TRIM_NEG6 | CMD_TRIM_NEG9 | CMD_TRIM_NEG12 => {
            "Attenuate meter input gain before detection to tame overly hot sources (does not alter speaker output)."
        }

        CMD_STUDIO_MS_TOGGLE => "Mid/Side routing: Left bay shows Mono Center (L+R), Right bay shows Stereo Width (L-R).",
        CMD_STUDIO_TP_TOGGLE => "4x Oversampling True Peak (ITU-R BS.1770): Catches inter-sample overs that cause DAC distortion.",
        CMD_STUDIO_LED_TOGGLE => "Toggle overload Clip LEDs. Click a glowing LED directly or press R / Space to clear latched clips.",
        CMD_STUDIO_GHOST_TOGGLE => "Peak-Hold Ghost Needle: Holds recent peak deflection for 1 second before smoothly falling back.",
        CMD_STUDIO_PHASE_TOGGLE => "Phase Correlation Strip (-1 to +1): Green (+1) is mono-safe; red (<0) warns of phase cancellation.",
        CMD_NUMERIC_READOUT => "Display live numeric dB/LUFS level and latched Peak Hold inside the lower dial bezel.",

        CMD_STUDIO_LED_HYBRID => "Hybrid LED: Glows soft amber/red above the 0 mark and latches bright red on digital clipping.",
        CMD_STUDIO_LED_REDLINE => "Redline LED: Glows continuously whenever the needle crosses the 0 mark; never latches.",
        CMD_STUDIO_LED_DIGITAL => "Digital Clip LED: Stays dark during normal playback; flashes soft red on Warn and latches bright red on Clip.",
        CMD_CLIP_THRESH_STD => "Standard Clip Threshold: Soft warn at -1.0 dBFS, bright red sticky latch at 0.0 dBFS.",
        CMD_CLIP_THRESH_DAC => "DAC-Safe Threshold: Soft warn at -2.0 dBTP, bright red sticky latch at -0.3 dBFS to catch Windows CAudioLimiter.",

        CMD_STUDIO_MODE_STD => "Standard Meter Mode: Uses selected VU/PPM ballistics and RMS or Peak-Matched detector.",
        CMD_STUDIO_MODE_LUFS_M => "LUFS Momentary (400 ms): K-weighted perceptual loudness centered on your chosen 0 Ref target.",
        CMD_STUDIO_MODE_LUFS_S => "LUFS Short-Term (3.0 s): Slower 3-second K-weighted loudness window ideal for checking song sections.",
        CMD_STUDIO_RESET_LATCHES => "Clear latched red Clip LEDs, Ghost needles, and numeric Peak Hold values (Shortcut: R, Space, or click LED).",

        CMD_TRAY_ICON_TOGGLE => "Show VUMeter icon in the Windows notification tray for quick hide/show and Settings access.",
        CMD_MIN_TO_TRAY_TOGGLE => "Minimizing the meter hides it cleanly into the system tray instead of the taskbar.",
        CMD_HIDE_TASKBAR_TOGGLE => "Remove the taskbar button so VUMeter lives purely in the system tray (tray-only mode).",
        CMD_CLICK_THROUGH => "Pass all mouse clicks straight through the meter window. Unlock via the shown global hotkey or tray icon.",
        CMD_ALWAYS_ON_TOP => "Keep the meter floating above FL Studio, browsers, games, and other desktop windows.",
        CMD_START_WITH_WINDOWS => "Register this specific profile in Windows CurrentVersion\\Run to launch automatically at sign-in.",

        CMD_PROFILE_LAUNCH_MSTR => "Spawn an isolated 'master' instance using vumeter_master.ini (protected by its own single-instance lock).",
        CMD_PROFILE_LAUNCH_MIC => "Spawn an isolated 'mic' instance using vumeter_mic.ini for simultaneous microphone monitoring.",
        CMD_PROFILE_LAUNCH_AUX1 => "Spawn an isolated 'aux1' instance using vumeter_aux1.ini with independent device and layout.",
        CMD_PROFILE_LAUNCH_AUX2 => "Spawn an isolated 'aux2' instance using vumeter_aux2.ini with independent device and layout.",

        CMD_THEME_IVORY => "Vintage Ivory: Classic cream Ernest Turner faceplate with dark charcoal ink.",
        CMD_THEME_AMBER => "Warm Studio Amber: Soft incandescent studio backlight easy on the eyes in dim rooms.",
        CMD_THEME_DARK => "Dark Broadcast: Matte obsidian faceplate with luminous markings for low-glare setups.",
        CMD_OPACITY_100 => "100% Opaque: Solid window with no DWM alpha compositing overhead.",
        CMD_OPACITY_85 => "85% Opacity: Subtle translucency for floating cleanly over DAWs and streams.",
        CMD_OPACITY_70 => "70% Opacity: High transparency for unobtrusive overlay monitoring.",
        CMD_IDLE_DIM_TOGGLE => "Tungsten Idle Dimming: Smoothly dims the dial after 10 s of silence and wakes instantly when audio returns.",
        CMD_BORDERLESS => "Borderless Mode: Removes titlebar. Drag anywhere to move; click the top-left corner for Settings.",

        CMD_LAYOUT_HORIZ => "Horizontal Stereo (8:3): Classic side-by-side Left and Right analog bays.",
        CMD_LAYOUT_VERT => "Vertical Stack (2:3): Stacked Top/Bottom bays tailored for side monitors and OBS docks.",
        CMD_LAYOUT_MONO => "Single Mono (4:3): Compact single dial showing combined (L+R) energy and worst-case clip LED.",
        CMD_LAYOUT_DUAL_SINGLE => "Single Dual-Needle (4:3): One compact dial layering Left (black) over Right (crimson) to spot pan drift.",

        CMD_SIZE_SMALL => "Resize to compact Small preset locked to the active layout aspect ratio.",
        CMD_SIZE_MEDIUM => "Resize to balanced Medium preset locked to the active layout aspect ratio.",
        CMD_SIZE_LARGE => "Resize to studio-desk Large preset locked to the active layout aspect ratio.",
        CMD_SIZE_XLARGE => "Resize to high-visibility Extra Large preset locked to the active layout aspect ratio.",
        _ => "",
    }
}