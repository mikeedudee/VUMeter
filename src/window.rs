use core::ffi::c_void;
use core::fmt::write;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use std::time::Instant;

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::Foundation::{
    BOOL, FALSE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, EndPaint, GetDC, HDC, InvalidateRect, PAINTSTRUCT, ReleaseDC,
    UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, ReleaseCapture, SetCapture,
    UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW,
    DefWindowProcW, DispatchMessageW, GWL_EXSTYLE, GWL_STYLE, GWLP_USERDATA, GetClientRect,
    GetCursorPos, GetMessageW, GetWindowLongW, GetWindowRect, HTBOTTOM, HTBOTTOMLEFT,
    HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTSYSMENU, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IsIconic, KillTimer, LWA_ALPHA, LoadCursorW,
    MINMAXINFO, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SC_MINIMIZE, SW_HIDE, SW_RESTORE, SW_SHOW, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongW, SetWindowPos, SetWindowTextW, ShowWindow,
    TranslateMessage, WM_CLOSE, WM_DESTROY, WM_ENTERMENULOOP, WM_ENTERSIZEMOVE, WM_ERASEBKGND,
    WM_EXITMENULOOP, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MENURBUTTONUP, WM_MENUSELECT, WM_MOUSEMOVE, WM_NCCREATE,
    WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_PAINT, WM_QUIT, WM_RBUTTONUP, WM_SIZE, WM_SIZING,
    WM_SYSCOMMAND, WM_TIMER, WMSZ_BOTTOM, WMSZ_BOTTOMLEFT, WMSZ_LEFT, WMSZ_TOP, WMSZ_TOPLEFT,
    WMSZ_TOPRIGHT, WNDCLASSEXW, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_VISIBLE,
};

#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW};

use crate::audio::{
    AudioEndpointInfo, AudioSampleSnapshot, ClearUiWakePending, FindActiveEndpointById,
    HasLiveAudioSignal, QueryDefaultPlaybackEndpoint, ReadAudioSnapshot, SetDspFeatureFlags,
    SetInputTrimLinear, StartAudioStream, StopAudioStream, WideBuffersEqual,
};
use crate::ballistics::{ClipLedState, MeterMode, ResetClipAndPeakLatches, StepBallistics};
use crate::config::{
    DialTheme, HOTKEY_CLICKTHROUGH_ID, LayoutMode, MODAL_TIMER_ID, MODAL_TIMER_MS, OpacityAlphaByte,
    OpacityPreset, StackWideWriter, WINDOW_EX_STYLE, WINDOW_STYLE_BORDERLESS, WINDOW_STYLE_FRAMED,
    WM_APP_AUDIO_WAKE, WM_APP_DEFAULT_DEVICE_CHANGED, WM_APP_TRAY_ICON,
};
use crate::device_watch::{ClearDefaultDevicePending, StartDeviceWatcher, StopDeviceWatcher};
use crate::framebuffer::{
    CompositeDirtyFrame, DestroySurfaces, DirtyBatch, DirtyRect, FrameVisuals, PresentDirtyBatch,
    PresentFrontBuffer, RebakeSurfaces, ResizeSurfaces,
};
use crate::geometry::{
    ComputeLayout, LayoutAspectRatio, LayoutMinMaxClient, LayoutPresetSize, MatchLayoutSizePreset,
};
use crate::icon::{AppIcons, CreateAppIcons, DestroyAppIcons};
use crate::menu::{HandleMenuRightClick, HandleMenuSelect, ShowSettingsMenu};
use crate::menu_help::{CreateMenuHelpWindow, DestroyMenuHelpWindow, HideMenuHelp};
use crate::persist::{LoadSettings, SaveSettings, SavedSettings};
use crate::profile::{
    AcquireProfileGuard, ActiveProfile, BuildProfileClassName, IDLE_DIM_TIMEOUT_MS,
    IDLE_DIM_TIMER_ID, PROFILE_CLASS_CAP, ParseActiveProfile, ReleaseProfileGuard, TrimGainLinear,
    TrimPreset, WM_APP_WAKE_INSTANCE,
};
use crate::scale::ScaleRange;
use crate::state::{AppState, BuildDspFlags, InitAppState};
use crate::tray::{AddTrayIcon, NotifyTrayClickThrough, RemoveTrayIcon};

const MIN_PRESENT_INTERVAL_SEC:    f32 = 0.0075;
const NUMERIC_UPDATE_INTERVAL_SEC: f32 = 0.110;
const NEEDLE_REDRAW_EPSILON:       f32 = 0.00025;
const PHASE_REDRAW_EPSILON:        f32 = 0.004;
const DIM_FADE_IN_RATE_PER_SEC:    f32 = 0.85;
const DIM_WAKE_RATE_PER_SEC:       f32 = 6.50;
const DIM_REDRAW_EPSILON:          f32 = 0.004;
const DIM_END_EPSILON:             f32 = 0.0005;
const BORDERLESS_GRIP_PX:          i32 = 8;
const BORDERLESS_MENU_ZONE_PX:     i32 = 32;
const DRAG_THRESHOLD_PX:           i32 = 4;
const LED_HIT_PAD_PX:              i32 = 6;
const VK_SPACE_CODE:               u32 = 0x20;
const VK_R_CODE:                   u32 = 0x52;
const VK_V_CODE:                   u32 = 0x56;
const VK_F12_CODE:                 u32 = 0x7B;

fn SetWindowUserData(hwnd: HWND, state_ptr: *mut AppState) {
    #[cfg(target_pointer_width = "64")]
    unsafe { let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize); }

    #[cfg(target_pointer_width = "32")]
    unsafe { let _ = SetWindowLongW(hwnd, GWLP_USERDATA, state_ptr as i32); }
}

fn GetWindowUserData(hwnd: HWND) -> *mut AppState {
    #[cfg(target_pointer_width = "64")]
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState }

    #[cfg(target_pointer_width = "32")]
    unsafe { GetWindowLongW(hwnd, GWLP_USERDATA) as *mut AppState }
}

fn ActiveWindowStyle(is_borderless: bool) -> u32 {
    if is_borderless { WINDOW_STYLE_BORDERLESS } else { WINDOW_STYLE_FRAMED }
}

fn ComputeFrameDelta(is_borderless: bool) -> (i32, i32) {
    if is_borderless {
        return (0, 0);
    }

    let mut rect: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let     ok:   BOOL = unsafe { AdjustWindowRectEx(&mut rect, WINDOW_STYLE_FRAMED, FALSE, WINDOW_EX_STYLE) };
    if ok == FALSE {
        return (0, 0);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn ComputeOuterWindowSize(client_w_px: u32, client_h_px: u32, is_borderless: bool) -> (i32, i32) {
    let (frame_w, frame_h): (i32, i32) = ComputeFrameDelta(is_borderless);
    ((client_w_px as i32) + frame_w, (client_h_px as i32) + frame_h)
}

fn UpdateWindowTitle(hwnd: HWND, state: &AppState) {
    let mut title_buf: [u16; 220]      = [0u16; 220];
    let mut writer:    StackWideWriter = StackWideWriter::New(&mut title_buf);

    let _ = write(&mut writer, format_args!("VUMeter"));
    if state.profile.is_custom {
        let _ = write(&mut writer, format_args!(" ["));
        writer.PushWideSlice(&state.profile.name_wide);
        let _ = write(&mut writer, format_args!("]"));
    }
    if state.is_click_through {
        let _ = write(&mut writer, format_args!(" [Click-Through: {}]", state.hotkey_label));
    }

    let _ = write(&mut writer, format_args!(" - "));
    if let Some(ep) = state.audio.active_endpoint.as_ref() {
        writer.PushWideSlice(&ep.name_wide);
    } else {
        let _ = write(&mut writer, format_args!("No Device Selected"));
    }

    let _ = unsafe { SetWindowTextW(hwnd, title_buf.as_ptr()) };
}

fn ApplyWindowExStyle(hwnd: HWND, state: &AppState) {
    let cur_ex:       u32  = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
    let need_layered: bool = state.opacity != OpacityPreset::Opaque100 || state.is_click_through;
    let mut new_ex:   u32  = cur_ex;

    if need_layered {
        new_ex |= WS_EX_LAYERED;
    } else {
        new_ex &= !WS_EX_LAYERED;
    }

    if state.is_click_through {
        new_ex |= WS_EX_TRANSPARENT;
    } else {
        new_ex &= !WS_EX_TRANSPARENT;
    }

    if state.hide_taskbar {
        new_ex = (new_ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
    } else {
        new_ex = (new_ex & !WS_EX_TOOLWINDOW) | WS_EX_APPWINDOW;
    }

    let taskbar_changed: bool = (cur_ex & (WS_EX_TOOLWINDOW | WS_EX_APPWINDOW))
        != (new_ex & (WS_EX_TOOLWINDOW | WS_EX_APPWINDOW));

    unsafe {
        if taskbar_changed && state.is_window_visible {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as i32);
        if need_layered {
            let _ = SetLayeredWindowAttributes(hwnd, 0, OpacityAlphaByte(state.opacity), LWA_ALPHA);
        }
        let _ = SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        if taskbar_changed && state.is_window_visible {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = InvalidateRect(hwnd, null(), FALSE);
    }
}

fn RegisterClickThroughHotkey(hwnd: HWND) -> &'static str {
    let candidates: [(u32, u32, &'static str); 3] = [
        (MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,             VK_V_CODE,   "Ctrl+Alt+V"),
        (MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_V_CODE,   "Ctrl+Alt+Shift+V"),
        (MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,             VK_F12_CODE, "Ctrl+Alt+F12"),
    ];

    for idx in 0..candidates.len() {
        let (mods, vk, label): (u32, u32, &'static str) = candidates[idx];
        let ok: BOOL = unsafe { RegisterHotKey(hwnd, HOTKEY_CLICKTHROUGH_ID, mods, vk) };
        if ok != FALSE {
            return label;
        }
    }

    "Tray Icon"
}

fn QuantizeTenthsDb(val_db: f32) -> i32 {
    (val_db.clamp(-100.0, 12.0) * 10.0).round() as i32
}

fn SyncNumericDisplayCache(state: &mut AppState, force: bool) {
    if !state.ballistics.show_numeric {
        return;
    }

    let now:     Instant = Instant::now();
    let elapsed: f32     = now.duration_since(state.last_numeric_time).as_secs_f32();
    if force || elapsed >= NUMERIC_UPDATE_INTERVAL_SEC {
        state.last_numeric_time = now;
        state.disp_live_l_tdb   = QuantizeTenthsDb(state.ballistics.left.live_db);
        state.disp_live_r_tdb   = QuantizeTenthsDb(state.ballistics.right.live_db);
        state.disp_peak_l_tdb   = QuantizeTenthsDb(state.ballistics.left.peak_hold_db);
        state.disp_peak_r_tdb   = QuantizeTenthsDb(state.ballistics.right.peak_hold_db);
    }
}

fn StepDimEnvelope(state: &mut AppState, dt_sec: f32) -> bool {
    let clamped_dt: f32 = dt_sec.clamp(0.0005, 0.050);
    let target_dim: f32 = if state.idle_dim_enabled && state.is_idle_dimmed { 1.0 } else { 0.0 };

    if target_dim > state.dim_amount {
        state.dim_amount = (state.dim_amount + (DIM_FADE_IN_RATE_PER_SEC * clamped_dt)).min(1.0);
    } else if target_dim < state.dim_amount {
        state.dim_amount = (state.dim_amount - (DIM_WAKE_RATE_PER_SEC * clamped_dt)).max(0.0);
    }

    (state.dim_amount - target_dim).abs() > DIM_END_EPSILON
}

fn BuildFrameVisuals(state: &AppState) -> FrameVisuals {
    FrameVisuals {
        theme:            state.theme,
        left_vu_norm:     state.ballistics.left.pos_norm,
        right_vu_norm:    state.ballistics.right.pos_norm,
        show_ghost:       state.ballistics.show_ghost,
        left_ghost_norm:  state.ballistics.left.ghost_pos_norm,
        right_ghost_norm: state.ballistics.right.ghost_pos_norm,
        show_clip_led:    state.ballistics.show_clip_led,
        left_led:         state.ballistics.left.led_state,
        right_led:        state.ballistics.right.led_state,
        show_phase_strip: state.ballistics.show_phase_strip,
        phase_corr:       state.ballistics.phase_corr,
        show_numeric:     state.ballistics.show_numeric,
        is_lufs_units:    state.ballistics.meter_mode != MeterMode::Standard,
        live_l_tdb:       state.disp_live_l_tdb,
        live_r_tdb:       state.disp_live_r_tdb,
        peak_l_tdb:       state.disp_peak_l_tdb,
        peak_r_tdb:       state.disp_peak_r_tdb,
        dim_amount:       state.dim_amount,
    }
}

fn RecordRenderedVisuals(state: &mut AppState, vis: &FrameVisuals) {
    state.last_rendered_l       = vis.left_vu_norm;
    state.last_rendered_r       = vis.right_vu_norm;
    state.last_rendered_ghost_l = vis.left_ghost_norm;
    state.last_rendered_ghost_r = vis.right_ghost_norm;
    state.last_rendered_led_l   = vis.left_led;
    state.last_rendered_led_r   = vis.right_led;
    state.last_rendered_phase   = vis.phase_corr;
    state.last_rendered_live_l  = vis.live_l_tdb;
    state.last_rendered_live_r  = vis.live_r_tdb;
    state.last_rendered_peak_l  = vis.peak_l_tdb;
    state.last_rendered_peak_r  = vis.peak_r_tdb;
    state.last_rendered_dim     = vis.dim_amount;
    state.force_redraw          = false;
}

fn ForceCompositeAndInvalidate(hwnd: HWND, state: &mut AppState) {
    SyncNumericDisplayCache(state, true);
    let vis: FrameVisuals = BuildFrameVisuals(state);
    let _                 = CompositeDirtyFrame(&mut state.surfaces, &vis);
    RecordRenderedVisuals(state, &vis);
    let _                 = unsafe { InvalidateRect(hwnd, null(), FALSE) };
}

pub fn ApplyInputTrim(hwnd: HWND, state: &mut AppState, preset: TrimPreset) {
    state.input_trim = preset;
    SetInputTrimLinear(TrimGainLinear(preset));
    ResetStudioLatches(hwnd, state);
}

pub fn ApplyScaleRange(hwnd: HWND, state: &mut AppState, new_scale: ScaleRange) {
    if state.ballistics.scale_range == new_scale {
        return;
    }

    state.ballistics.scale_range = new_scale;
    ResetClipAndPeakLatches(&mut state.ballistics);
    RebakeSurfaces(
        hwnd,
        &mut state.surfaces,
        state.theme,
        state.is_mid_side,
        state.ballistics.meter_mode,
        state.ballistics.scale_range,
        true,
    );
    state.force_redraw = true;
    ForceCompositeAndInvalidate(hwnd, state);
}

pub fn ToggleIdleDim(hwnd: HWND, state: &mut AppState) {
    state.idle_dim_enabled = !state.idle_dim_enabled;
    if !state.idle_dim_enabled {
        let _                = unsafe { KillTimer(hwnd, IDLE_DIM_TIMER_ID) };
        state.is_idle_dimmed = false;
        state.dim_amount     = 0.0;
        state.force_redraw   = true;
        ForceCompositeAndInvalidate(hwnd, state);
    } else if !state.is_animating && state.is_window_visible && !HasLiveAudioSignal() {
        let _ = unsafe { SetTimer(hwnd, IDLE_DIM_TIMER_ID, IDLE_DIM_TIMEOUT_MS, None) };
    }
}

pub fn ApplyStudioDspChange(hwnd: HWND, state: &mut AppState, rebake_dial: bool) {
    SetDspFeatureFlags(BuildDspFlags(state));

    if !state.ballistics.show_clip_led {
        state.ballistics.left.clip_latched  = false;
        state.ballistics.right.clip_latched = false;
        state.ballistics.left.led_state     = ClipLedState::Off;
        state.ballistics.right.led_state    = ClipLedState::Off;
    }

    if rebake_dial {
        RebakeSurfaces(
            hwnd,
            &mut state.surfaces,
            state.theme,
            state.is_mid_side,
            state.ballistics.meter_mode,
            state.ballistics.scale_range,
            true,
        );
    }

    state.force_redraw = true;
    ForceCompositeAndInvalidate(hwnd, state);
}

pub fn ResetStudioLatches(hwnd: HWND, state: &mut AppState) {
    ResetClipAndPeakLatches(&mut state.ballistics);
    state.force_redraw = true;
    ForceCompositeAndInvalidate(hwnd, state);
}

pub fn SelectAudioEndpoint(hwnd: HWND, state: &mut AppState, endpoint: AudioEndpointInfo) {
    let _                = unsafe { KillTimer(hwnd, IDLE_DIM_TIMER_ID) };
    state.is_idle_dimmed = false;
    ResetClipAndPeakLatches(&mut state.ballistics);
    StartAudioStream(&mut state.audio, hwnd, endpoint);
    UpdateWindowTitle(hwnd, state);
    state.last_frame_time = Instant::now();
    state.force_redraw    = true;
    state.is_animating    = state.is_window_visible;
}

fn BindDefaultPlaybackIfChanged(hwnd: HWND, state: &mut AppState) {
    let Some(default_ep) = QueryDefaultPlaybackEndpoint() else {
        StopAudioStream(&mut state.audio);
        state.audio.active_endpoint = None;
        UpdateWindowTitle(hwnd, state);
        return;
    };

    let already_bound: bool = match &state.audio.active_endpoint {
        Some(cur) => cur.is_loopback && WideBuffersEqual(&cur.id_wide, &default_ep.id_wide),
        None      => false,
    };

    if !already_bound {
        SelectAudioEndpoint(hwnd, state, default_ep);
    }
}

pub fn EnableFollowDefaultPlayback(hwnd: HWND, state: &mut AppState) {
    state.follow_default_playback = true;
    BindDefaultPlaybackIfChanged(hwnd, state);
}

fn HandleDefaultDeviceChanged(hwnd: HWND, state: &mut AppState) {
    ClearDefaultDevicePending();
    if !state.follow_default_playback {
        return;
    }
    BindDefaultPlaybackIfChanged(hwnd, state);
}

pub fn ApplyMeterSize(hwnd: HWND, state: &mut AppState, preset_idx: usize) {
    if preset_idx >= 4 {
        return;
    }

    state.active_size_idx = Some(preset_idx);
    let (cw, ch):       (u32, u32) = LayoutPresetSize(state.layout_mode, preset_idx);
    let (win_w, win_h): (i32, i32) = ComputeOuterWindowSize(cw, ch, state.is_borderless);

    let _ = unsafe {
        SetWindowPos(hwnd, null_mut(), 0, 0, win_w, win_h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE)
    };
}

pub fn ApplyLayoutMode(hwnd: HWND, state: &mut AppState, new_mode: LayoutMode) {
    if state.layout_mode == new_mode {
        return;
    }

    let mut cli_rect: RECT       = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let _                        = unsafe { GetClientRect(hwnd, &mut cli_rect) };
    let     cur_cw:   u32        = (cli_rect.right - cli_rect.left).max(1) as u32;
    let     cur_ch:   u32        = (cli_rect.bottom - cli_rect.top).max(1) as u32;
    let     old_mode: LayoutMode = state.layout_mode;

    state.layout_mode = new_mode;

    let (target_cw, target_ch): (u32, u32) = if let Some(preset_idx) = state.active_size_idx {
        LayoutPresetSize(new_mode, preset_idx)
    } else {
        let base_h: u32 = if old_mode == LayoutMode::VerticalStack { (cur_ch / 2).max(120) } else { cur_ch };
        let raw_h:  u32 = if new_mode == LayoutMode::VerticalStack { base_h * 2 } else { base_h };
        let (min_w, min_h, max_w, max_h): (u32, u32, u32, u32) = LayoutMinMaxClient(new_mode);
        let (ar_w, ar_h):                 (i32, i32)           = LayoutAspectRatio(new_mode);
        let clamped_h:                    u32                  = raw_h.clamp(min_h, max_h);
        let clamped_w:                    u32                  = (((clamped_h as i32) * ar_w) / ar_h)
            .clamp(min_w as i32, max_w as i32) as u32;
        (clamped_w, clamped_h)
    };

    if target_cw == cur_cw && target_ch == cur_ch {
        state.surfaces.layout = ComputeLayout(cur_cw, cur_ch, new_mode);
        RebakeSurfaces(
            hwnd,
            &mut state.surfaces,
            state.theme,
            state.is_mid_side,
            state.ballistics.meter_mode,
            state.ballistics.scale_range,
            true,
        );
        ForceCompositeAndInvalidate(hwnd, state);
    } else {
        let (win_w, win_h): (i32, i32) = ComputeOuterWindowSize(target_cw, target_ch, state.is_borderless);
        let _                          = unsafe {
            SetWindowPos(hwnd, null_mut(), 0, 0, win_w, win_h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE)
        };
    }
}

pub fn ApplyDialTheme(hwnd: HWND, state: &mut AppState, theme: DialTheme) {
    if state.theme == theme {
        return;
    }
    state.theme = theme;
    RebakeSurfaces(
        hwnd,
        &mut state.surfaces,
        state.theme,
        state.is_mid_side,
        state.ballistics.meter_mode,
        state.ballistics.scale_range,
        true,
    );
    ForceCompositeAndInvalidate(hwnd, state);
}

pub fn ApplyOpacity(hwnd: HWND, state: &mut AppState, preset: OpacityPreset) {
    state.opacity = preset;
    ApplyWindowExStyle(hwnd, state);
}

pub fn ToggleAlwaysOnTop(hwnd: HWND, state: &mut AppState) {
    state.is_always_on_top = !state.is_always_on_top;
    let insert_after: HWND = if state.is_always_on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let _                  = unsafe {
        SetWindowPos(hwnd, insert_after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)
    };
}

pub fn ToggleTrayIcon(hwnd: HWND, state: &mut AppState) {
    if state.show_tray_icon {
        state.show_tray_icon   = false;
        state.minimize_to_tray = false;
        let need_style: bool   = state.hide_taskbar || state.is_click_through;
        state.hide_taskbar     = false;
        state.is_click_through = false;
        if need_style {
            ApplyWindowExStyle(hwnd, state);
            UpdateWindowTitle(hwnd, state);
        }
        if !state.is_window_visible {
            ShowWindowFromTray(hwnd, state);
        }
        RemoveTrayIcon(hwnd);
    } else {
        state.show_tray_icon = AddTrayIcon(hwnd, state.tray_icon, &state.profile);
    }
}

pub fn ToggleMinimizeToTray(state: &mut AppState) {
    if state.show_tray_icon {
        state.minimize_to_tray = !state.minimize_to_tray;
    }
}

pub fn ToggleHideTaskbar(hwnd: HWND, state: &mut AppState) {
    state.hide_taskbar = !state.hide_taskbar;
    if state.hide_taskbar && !state.show_tray_icon {
        state.show_tray_icon = AddTrayIcon(hwnd, state.tray_icon, &state.profile);
    }
    ApplyWindowExStyle(hwnd, state);
}

pub fn ToggleClickThrough(hwnd: HWND, state: &mut AppState) {
    state.is_click_through = !state.is_click_through;
    if state.is_click_through && !state.show_tray_icon {
        state.show_tray_icon = AddTrayIcon(hwnd, state.tray_icon, &state.profile);
    }
    ApplyWindowExStyle(hwnd, state);
    UpdateWindowTitle(hwnd, state);
    if state.is_click_through && state.show_tray_icon {
        NotifyTrayClickThrough(hwnd, state.hotkey_label, &state.profile);
    }
}

fn HideWindowToTray(hwnd: HWND, state: &mut AppState) {
    let _                   = unsafe { KillTimer(hwnd, IDLE_DIM_TIMER_ID) };
    state.is_window_visible = false;
    state.is_animating      = false;
    let _                   = unsafe { ShowWindow(hwnd, SW_HIDE) };
}

fn ShowWindowFromTray(hwnd: HWND, state: &mut AppState) {
    let _                   = unsafe { KillTimer(hwnd, IDLE_DIM_TIMER_ID) };
    state.is_window_visible = true;
    state.is_idle_dimmed    = false;
    state.dim_amount        = 0.0;
    state.last_frame_time   = Instant::now();
    state.force_redraw      = true;
    state.is_animating      = true;
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        if IsIconic(hwnd) != FALSE {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    ForceCompositeAndInvalidate(hwnd, state);
}

pub fn ToggleWindowVisibilityFromTray(hwnd: HWND, state: &mut AppState) {
    if state.is_window_visible {
        HideWindowToTray(hwnd, state);
    } else {
        ShowWindowFromTray(hwnd, state);
    }
}

pub fn ToggleBorderless(hwnd: HWND, state: &mut AppState) {
    let mut cli_rect:  RECT  = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut origin_pt: POINT = POINT { x: 0, y: 0 };
    let _                    = unsafe { GetClientRect(hwnd, &mut cli_rect) };
    let _                    = unsafe { ClientToScreen(hwnd, &mut origin_pt) };

    state.is_borderless = !state.is_borderless;

    let     vis_bit:   u32  = if state.is_window_visible { WS_VISIBLE } else { 0 };
    let     new_style: u32  = ActiveWindowStyle(state.is_borderless) | vis_bit;
    let mut target:    RECT = RECT {
        left:   origin_pt.x,
        top:    origin_pt.y,
        right:  origin_pt.x + (cli_rect.right - cli_rect.left),
        bottom: origin_pt.y + (cli_rect.bottom - cli_rect.top),
    };

    if !state.is_borderless {
        let _ = unsafe { AdjustWindowRectEx(&mut target, WINDOW_STYLE_FRAMED, FALSE, WINDOW_EX_STYLE) };
    }

    unsafe {
        let _ = SetWindowLongW(hwnd, GWL_STYLE, new_style as i32);
        let _ = SetWindowPos(
            hwnd,
            null_mut(),
            target.left,
            target.top,
            target.right - target.left,
            target.bottom - target.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

fn HandleMinMaxInfo(lparam: LPARAM, is_borderless: bool, layout_mode: LayoutMode) {
    let mmi_ptr: *mut MINMAXINFO = lparam as *mut MINMAXINFO;
    if mmi_ptr.is_null() {
        return;
    }

    let (min_cw, min_ch, max_cw, max_ch): (u32, u32, u32, u32) = LayoutMinMaxClient(layout_mode);
    let (min_w, min_h):                   (i32, i32)           = ComputeOuterWindowSize(min_cw, min_ch, is_borderless);
    let (max_w, max_h):                   (i32, i32)           = ComputeOuterWindowSize(max_cw, max_ch, is_borderless);

    unsafe {
        (*mmi_ptr).ptMinTrackSize.x = min_w;
        (*mmi_ptr).ptMinTrackSize.y = min_h;
        (*mmi_ptr).ptMaxTrackSize.x = max_w;
        (*mmi_ptr).ptMaxTrackSize.y = max_h;
    }
}

fn HandleAspectSizing(edge: u32, lparam: LPARAM, is_borderless: bool, layout_mode: LayoutMode) {
    let rect_ptr: *mut RECT = lparam as *mut RECT;
    if rect_ptr.is_null() {
        return;
    }

    let (min_cw, min_ch, max_cw, max_ch): (u32, u32, u32, u32) = LayoutMinMaxClient(layout_mode);
    let (ar_w, ar_h):                     (i32, i32)           = LayoutAspectRatio(layout_mode);
    let (frame_w, frame_h):               (i32, i32)           = ComputeFrameDelta(is_borderless);
    let rect:                             &mut RECT            = unsafe { &mut *rect_ptr };
    let raw_cw:                           i32                  = (rect.right - rect.left - frame_w).clamp(min_cw as i32, max_cw as i32);
    let raw_ch:                           i32                  = (rect.bottom - rect.top - frame_h).clamp(min_ch as i32, max_ch as i32);

    let (target_cw, target_ch): (i32, i32) = if edge == WMSZ_TOP || edge == WMSZ_BOTTOM {
        let cw: i32 = ((raw_ch * ar_w) / ar_h).clamp(min_cw as i32, max_cw as i32);
        let ch: i32 = ((cw * ar_h) / ar_w).clamp(min_ch as i32, max_ch as i32);
        (cw, ch)
    } else {
        let ch: i32 = ((raw_cw * ar_h) / ar_w).clamp(min_ch as i32, max_ch as i32);
        let cw: i32 = ((ch * ar_w) / ar_h).clamp(min_cw as i32, max_cw as i32);
        (cw, ch)
    };

    let new_w: i32 = target_cw + frame_w;
    let new_h: i32 = target_ch + frame_h;

    if edge == WMSZ_LEFT || edge == WMSZ_TOPLEFT || edge == WMSZ_BOTTOMLEFT {
        rect.left = rect.right - new_w;
    } else {
        rect.right = rect.left + new_w;
    }

    if edge == WMSZ_TOP || edge == WMSZ_TOPLEFT || edge == WMSZ_TOPRIGHT {
        rect.top = rect.bottom - new_h;
    } else {
        rect.bottom = rect.top + new_h;
    }
}

fn HandleBorderlessHitTest(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let x_px: i32 = ((lparam as usize) & 0xFFFF) as u16 as i16 as i32;
    let y_px: i32 = (((lparam as usize) >> 16) & 0xFFFF) as u16 as i16 as i32;

    let mut rect: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == FALSE {
        return HTCLIENT as LRESULT;
    }

    let on_left:   bool = x_px < rect.left + BORDERLESS_GRIP_PX;
    let on_right:  bool = x_px >= rect.right - BORDERLESS_GRIP_PX;
    let on_top:    bool = y_px < rect.top + BORDERLESS_GRIP_PX;
    let on_bottom: bool = y_px >= rect.bottom - BORDERLESS_GRIP_PX;

    match (on_left, on_right, on_top, on_bottom) {
        (true,  false, true,  false) => HTTOPLEFT as LRESULT,
        (false, true,  true,  false) => HTTOPRIGHT as LRESULT,
        (true,  false, false, true)  => HTBOTTOMLEFT as LRESULT,
        (false, true,  false, true)  => HTBOTTOMRIGHT as LRESULT,
        (true,  false, false, false) => HTLEFT as LRESULT,
        (false, true,  false, false) => HTRIGHT as LRESULT,
        (false, false, true,  false) => HTTOP as LRESULT,
        (false, false, false, true)  => HTBOTTOM as LRESULT,
        _                            => HTCLIENT as LRESULT,
    }
}

fn PaintWindow(hwnd: HWND, state: &AppState) {
    let mut ps:  PAINTSTRUCT = unsafe { zeroed() };
    let     hdc: HDC         = unsafe { BeginPaint(hwnd, &mut ps) };

    if !hdc.is_null() {
        PresentFrontBuffer(hdc, &state.surfaces);
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }
}

fn VisualsNeedRedraw(state: &AppState, vis: &FrameVisuals) -> bool {
    let num_changed: bool = vis.show_numeric
        && (vis.live_l_tdb != state.last_rendered_live_l
            || vis.live_r_tdb != state.last_rendered_live_r
            || vis.peak_l_tdb != state.last_rendered_peak_l
            || vis.peak_r_tdb != state.last_rendered_peak_r);

    let at_bright_now:  bool = vis.dim_amount <= DIM_END_EPSILON;
    let at_bright_prev: bool = state.last_rendered_dim <= DIM_END_EPSILON;
    let at_dim_now:     bool = vis.dim_amount >= (1.0 - DIM_END_EPSILON);
    let at_dim_prev:    bool = state.last_rendered_dim >= (1.0 - DIM_END_EPSILON);
    let dim_changed:    bool = (vis.dim_amount - state.last_rendered_dim).abs() > DIM_REDRAW_EPSILON
        || (at_bright_now != at_bright_prev)
        || (at_dim_now != at_dim_prev);

    state.force_redraw
        || num_changed
        || dim_changed
        || (vis.left_vu_norm - state.last_rendered_l).abs() > NEEDLE_REDRAW_EPSILON
        || (vis.right_vu_norm - state.last_rendered_r).abs() > NEEDLE_REDRAW_EPSILON
        || (vis.left_ghost_norm - state.last_rendered_ghost_l).abs() > NEEDLE_REDRAW_EPSILON
        || (vis.right_ghost_norm - state.last_rendered_ghost_r).abs() > NEEDLE_REDRAW_EPSILON
        || vis.left_led != state.last_rendered_led_l
        || vis.right_led != state.last_rendered_led_r
        || (vis.phase_corr - state.last_rendered_phase).abs() > PHASE_REDRAW_EPSILON
}

fn StepAndPresentFrame(hwnd: HWND, state: &mut AppState) -> bool {
    ClearUiWakePending();
    if !state.is_window_visible {
        state.is_animating = false;
        return false;
    }

    let now:    Instant = Instant::now();
    let dt_sec: f32     = now.duration_since(state.last_frame_time).as_secs_f32();
    state.last_frame_time = now;

    let snap:              AudioSampleSnapshot = ReadAudioSnapshot();
    let live_audio:        bool                = HasLiveAudioSignal();
    let ballistics_active: bool                = StepBallistics(&mut state.ballistics, &snap, dt_sec);

    if (live_audio || ballistics_active) && state.is_idle_dimmed {
        state.is_idle_dimmed = false;
        let _                = unsafe { KillTimer(hwnd, IDLE_DIM_TIMER_ID) };
    }

    let dim_moving: bool = StepDimEnvelope(state, dt_sec);
    SyncNumericDisplayCache(state, false);
    let vis:        FrameVisuals = BuildFrameVisuals(state);

    if VisualsNeedRedraw(state, &vis) {
        let batch: DirtyBatch = CompositeDirtyFrame(&mut state.surfaces, &vis);
        RecordRenderedVisuals(state, &vis);

        let hdc: HDC = unsafe { GetDC(hwnd) };
        if !hdc.is_null() {
            PresentDirtyBatch(hdc, &state.surfaces, &batch);
            let _ = unsafe { ReleaseDC(hwnd, hdc) };
        }
    }

    state.is_animating = ballistics_active || live_audio || dim_moving;
    if !state.is_animating && state.idle_dim_enabled && !state.is_idle_dimmed {
        let _ = unsafe { SetTimer(hwnd, IDLE_DIM_TIMER_ID, IDLE_DIM_TIMEOUT_MS, None) };
    }

    state.is_animating
}

pub fn EnterModalLoop(hwnd: HWND, state: &mut AppState) {
    if state.modal_depth == 0 {
        state.last_frame_time = Instant::now();
        let _                 = unsafe { SetTimer(hwnd, MODAL_TIMER_ID, MODAL_TIMER_MS, None) };
    }
    state.modal_depth = state.modal_depth.saturating_add(1);
}

pub fn ExitModalLoop(hwnd: HWND, state: &mut AppState) {
    if state.modal_depth == 0 {
        return;
    }
    state.modal_depth -= 1;
    if state.modal_depth == 0 {
        let _ = unsafe { KillTimer(hwnd, MODAL_TIMER_ID) };
    }
}

fn HandleExitSizeMove(hwnd: HWND, state: &mut AppState) {
    ExitModalLoop(hwnd, state);
    state.is_in_sizemove = false;

    if state.did_resize_in_drag {
        state.did_resize_in_drag = false;
        RebakeSurfaces(
            hwnd,
            &mut state.surfaces,
            state.theme,
            state.is_mid_side,
            state.ballistics.meter_mode,
            state.ballistics.scale_range,
            true,
        );
        ForceCompositeAndInvalidate(hwnd, state);
    }
    SaveSettings(hwnd, state);
}

fn HandleResizeMessage(hwnd: HWND, state: &mut AppState, lparam: LPARAM) {
    let width_px:  u32 = (lparam as usize & 0xFFFF) as u32;
    let height_px: u32 = ((lparam as usize >> 16) & 0xFFFF) as u32;

    state.active_size_idx = MatchLayoutSizePreset(state.layout_mode, width_px, height_px);
    if state.is_in_sizemove {
        state.did_resize_in_drag = true;
    }

    let use_ssaa: bool = !state.is_in_sizemove;
    if ResizeSurfaces(
        hwnd,
        &mut state.surfaces,
        width_px,
        height_px,
        state.theme,
        state.layout_mode,
        state.is_mid_side,
        state.ballistics.meter_mode,
        state.ballistics.scale_range,
        use_ssaa,
    ) {
        ForceCompositeAndInvalidate(hwnd, state);
    }
}

fn HandleBorderlessMouseDown(hwnd: HWND, state: &mut AppState) {
    if !state.is_borderless {
        return;
    }

    let mut pt: POINT = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } != FALSE {
        state.lbtn_down       = true;
        state.lbtn_start_x_px = pt.x;
        state.lbtn_start_y_px = pt.y;
        let _                 = unsafe { SetCapture(hwnd) };
    }
}

fn ShouldStartBorderlessDrag(state: &mut AppState) -> bool {
    if !state.is_borderless || !state.lbtn_down {
        return false;
    }

    let mut pt: POINT = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } == FALSE {
        return false;
    }

    let dx_px: i32 = (pt.x - state.lbtn_start_x_px).abs();
    let dy_px: i32 = (pt.y - state.lbtn_start_y_px).abs();
    if dx_px >= DRAG_THRESHOLD_PX || dy_px >= DRAG_THRESHOLD_PX {
        state.lbtn_down = false;
        return true;
    }

    false
}

fn ResolveLeftClickOpenMenu(hwnd: HWND, state: &mut AppState) -> bool {
    if !state.is_borderless || !state.lbtn_down {
        return false;
    }

    state.lbtn_down = false;
    let _           = unsafe { ReleaseCapture() };

    let mut pt:   POINT = POINT { x: 0, y: 0 };
    let mut rect: RECT  = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetCursorPos(&mut pt) } == FALSE || unsafe { GetWindowRect(hwnd, &mut rect) } == FALSE {
        return false;
    }

    let rel_x_px: i32 = pt.x - rect.left;
    let rel_y_px: i32 = pt.y - rect.top;

    rel_x_px >= 0
        && rel_x_px <= BORDERLESS_MENU_ZONE_PX
        && rel_y_px >= 0
        && rel_y_px <= BORDERLESS_MENU_ZONE_PX
}

fn RectContainsPadded(rect: DirtyRect, x_px: i32, y_px: i32, pad_px: i32) -> bool {
    if !rect.valid {
        return false;
    }
    let min_x: i32 = (rect.min_x as i32) - pad_px;
    let max_x: i32 = (rect.max_x as i32) + pad_px;
    let min_y: i32 = (rect.min_y as i32) - pad_px;
    let max_y: i32 = (rect.max_y as i32) + pad_px;
    x_px >= min_x && x_px <= max_x && y_px >= min_y && y_px <= max_y
}

fn TryResetLatchOnClick(hwnd: HWND, state: &mut AppState, lparam: LPARAM) {
    let cx_px: i32 = ((lparam as usize) & 0xFFFF) as u16 as i16 as i32;
    let cy_px: i32 = (((lparam as usize) >> 16) & 0xFFFF) as u16 as i16 as i32;

    let hit_led: bool = state.ballistics.show_clip_led
        && (RectContainsPadded(state.surfaces.prev_left_led_rect, cx_px, cy_px, LED_HIT_PAD_PX)
            || RectContainsPadded(state.surfaces.prev_right_led_rect, cx_px, cy_px, LED_HIT_PAD_PX));

    let hit_num: bool = state.ballistics.show_numeric
        && (state.surfaces.prev_left_num_rect.ContainsPoint(cx_px, cy_px)
            || state.surfaces.prev_right_num_rect.ContainsPoint(cx_px, cy_px));

    if hit_led || hit_num {
        ResetStudioLatches(hwnd, state);
    }
}

fn HandleTrayIconMessage(hwnd: HWND, state_ptr: *mut AppState, lparam: LPARAM) {
    let mouse_msg: u32 = (lparam as usize & 0xFFFF) as u32;
    if mouse_msg == WM_LBUTTONUP || mouse_msg == WM_LBUTTONDBLCLK {
        ToggleWindowVisibilityFromTray(hwnd, unsafe { &mut *state_ptr });
    } else if mouse_msg == WM_RBUTTONUP {
        let mut pt: POINT = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } != FALSE {
            ShowSettingsMenu(hwnd, state_ptr, pt.x, pt.y, true);
        }
    }
}

fn HandleDestroyMessage(hwnd: HWND, state: &mut AppState) {
    let _             = unsafe { KillTimer(hwnd, MODAL_TIMER_ID) };
    let _             = unsafe { KillTimer(hwnd, IDLE_DIM_TIMER_ID) };
    let _             = unsafe { UnregisterHotKey(hwnd, HOTKEY_CLICKTHROUGH_ID) };
    state.modal_depth = 0;
    state.active_menu = null_mut();
    DestroyMenuHelpWindow(&mut state.menu_help);
    RemoveTrayIcon(hwnd);
    StopDeviceWatcher(&mut state.watcher);
    StopAudioStream(&mut state.audio);
    DestroySurfaces(&mut state.surfaces);
    unsafe { PostQuitMessage(0) };
}

unsafe extern "system" fn WindowProc(
    hwnd:   HWND,
    msg:    u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs_ptr: *const CREATESTRUCTW = lparam as *const CREATESTRUCTW;
        if !cs_ptr.is_null() {
            SetWindowUserData(hwnd, (*cs_ptr).lpCreateParams.cast::<AppState>());
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let state_ptr: *mut AppState = GetWindowUserData(hwnd);
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    match msg {
        WM_ERASEBKGND    => 1,
        WM_GETMINMAXINFO => { HandleMinMaxInfo(lparam, (*state_ptr).is_borderless, (*state_ptr).layout_mode); 0 }
        WM_SIZING        => { HandleAspectSizing(wparam as u32, lparam, (*state_ptr).is_borderless, (*state_ptr).layout_mode); 1 }
        WM_NCHITTEST     => if (*state_ptr).is_borderless { HandleBorderlessHitTest(hwnd, lparam) } else { DefWindowProcW(hwnd, msg, wparam, lparam) },
        WM_ENTERMENULOOP => { EnterModalLoop(hwnd, &mut *state_ptr); 0 }
        WM_EXITMENULOOP  => {
            HideMenuHelp(&mut (*state_ptr).menu_help);
            ExitModalLoop(hwnd, &mut *state_ptr);
            0
        }
        WM_MENUSELECT    => { HandleMenuSelect(hwnd, state_ptr, wparam, lparam); 0 }
        WM_MENURBUTTONUP => { HandleMenuRightClick(hwnd, state_ptr, wparam, lparam); 0 }
        WM_ENTERSIZEMOVE => {
            let state: &mut AppState = &mut *state_ptr;
            state.is_in_sizemove     = true;
            state.did_resize_in_drag = false;
            EnterModalLoop(hwnd, state);
            0
        }
        WM_EXITSIZEMOVE => { HandleExitSizeMove(hwnd, &mut *state_ptr); 0 }
        WM_TIMER => {
            let state: &mut AppState = &mut *state_ptr;
            if wparam == MODAL_TIMER_ID {
                if state.is_window_visible && (state.is_animating || HasLiveAudioSignal()) {
                    let _ = StepAndPresentFrame(hwnd, state);
                }
            } else if wparam == IDLE_DIM_TIMER_ID {
                let _ = KillTimer(hwnd, IDLE_DIM_TIMER_ID);
                if state.idle_dim_enabled && state.is_window_visible && !HasLiveAudioSignal() {
                    state.is_idle_dimmed  = true;
                    state.last_frame_time = Instant::now();
                    state.is_animating    = true;
                }
            }
            0
        }
        WM_SIZE        => { HandleResizeMessage(hwnd, &mut *state_ptr, lparam); 0 }
        WM_PAINT       => { PaintWindow(hwnd, &*state_ptr); 0 }
        WM_KEYDOWN     => {
            let vk: u32 = wparam as u32;
            if vk == VK_R_CODE || vk == VK_SPACE_CODE {
                ResetStudioLatches(hwnd, &mut *state_ptr);
            }
            0
        }
        WM_LBUTTONDOWN => { HandleBorderlessMouseDown(hwnd, &mut *state_ptr); 0 }
        WM_MOUSEMOVE   => {
            if ShouldStartBorderlessDrag(&mut *state_ptr) {
                let _ = ReleaseCapture();
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
            }
            0
        }
        WM_LBUTTONUP => {
            if ResolveLeftClickOpenMenu(hwnd, &mut *state_ptr) {
                let mut pt: POINT = POINT { x: 0, y: 0 };
                let _             = ClientToScreen(hwnd, &mut pt);
                ShowSettingsMenu(hwnd, state_ptr, pt.x, pt.y, false);
            } else {
                TryResetLatchOnClick(hwnd, &mut *state_ptr, lparam);
            }
            0
        }
        WM_NCLBUTTONDOWN => {
            if wparam == (HTSYSMENU as usize) {
                let mut pt: POINT = POINT { x: 0, y: 0 };
                let _             = ClientToScreen(hwnd, &mut pt);
                ShowSettingsMenu(hwnd, state_ptr, pt.x, pt.y, false);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SYSCOMMAND => {
            let sys_cmd: usize       = (wparam as usize) & 0xFFF0;
            let state: &mut AppState = &mut *state_ptr;
            if sys_cmd == (SC_MINIMIZE as usize) && state.show_tray_icon && state.minimize_to_tray {
                HideWindowToTray(hwnd, state);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_HOTKEY => {
            if (wparam as i32) == HOTKEY_CLICKTHROUGH_ID {
                let state: &mut AppState = &mut *state_ptr;
                ToggleClickThrough(hwnd, state);
                SaveSettings(hwnd, state);
            }
            0
        }
        WM_APP_AUDIO_WAKE => {
            let state: &mut AppState = &mut *state_ptr;
            let _                    = KillTimer(hwnd, IDLE_DIM_TIMER_ID);
            if state.is_window_visible {
                state.is_idle_dimmed  = false;
                state.last_frame_time = Instant::now();
                state.is_animating    = true;
            } else {
                ClearUiWakePending();
            }
            0
        }
        WM_APP_DEFAULT_DEVICE_CHANGED => { HandleDefaultDeviceChanged(hwnd, &mut *state_ptr); 0 }
        WM_APP_TRAY_ICON              => { HandleTrayIconMessage(hwnd, state_ptr, lparam); 0 }
        WM_APP_WAKE_INSTANCE          => { ShowWindowFromTray(hwnd, &mut *state_ptr); 0 }
        WM_CLOSE   => { SaveSettings(hwnd, &*state_ptr); DefWindowProcW(hwnd, msg, wparam, lparam) }
        WM_DESTROY => { HandleDestroyMessage(hwnd, &mut *state_ptr); 0 }
        _          => {
            let tb_msg: u32 = (*state_ptr).taskbar_created_msg;
            if tb_msg != 0 && msg == tb_msg && (*state_ptr).show_tray_icon {
                let _ = AddTrayIcon(hwnd, (*state_ptr).tray_icon, &(*state_ptr).profile);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

fn RegisterWindowClass(h_instance: HINSTANCE, class_name: *const u16, icons: &AppIcons) -> bool {
    let window_cls: WNDCLASSEXW = WNDCLASSEXW {
        cbSize:        size_of::<WNDCLASSEXW>() as u32,
        style:         CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc:   Some(WindowProc),
        cbClsExtra:    0,
        cbWndExtra:    0,
        hInstance:     h_instance,
        hIcon:         icons.large,
        hCursor:       unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        hbrBackground: null_mut(),
        lpszMenuName:  null(),
        lpszClassName: class_name,
        hIconSm:       icons.small,
    };

    unsafe { RegisterClassExW(&window_cls) != 0 }
}

fn RunEventLoop(hwnd: HWND, app_state: &mut AppState) {
    let mut msg: MSG = unsafe { zeroed() };

    loop {
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != FALSE {
            if msg.message == WM_QUIT {
                return;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }

        if app_state.is_animating && app_state.is_window_visible {
            let elapsed_sec: f32 = Instant::now().duration_since(app_state.last_frame_time).as_secs_f32();
            if elapsed_sec >= MIN_PRESENT_INTERVAL_SEC {
                let _ = StepAndPresentFrame(hwnd, app_state);
            }
            if app_state.is_animating && app_state.is_window_visible {
                let _ = unsafe { DwmFlush() };
            }
        } else {
            let status: BOOL = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
            if status <= 0 {
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
    }
}

fn RestoreInitialWindowOptions(hwnd: HWND, state: &mut AppState, saved: &SavedSettings) {
    CreateMenuHelpWindow(&mut state.menu_help, hwnd);

    if saved.is_always_on_top {
        let _ = unsafe { SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    ApplyWindowExStyle(hwnd, state);
    state.hotkey_label = RegisterClickThroughHotkey(hwnd);

    if state.show_tray_icon {
        state.show_tray_icon = AddTrayIcon(hwnd, state.tray_icon, &state.profile);
    }

    SetDspFeatureFlags(BuildDspFlags(state));
    SetInputTrimLinear(TrimGainLinear(state.input_trim));
    let _ = StartDeviceWatcher(&mut state.watcher, hwnd);

    let initial_ep: Option<AudioEndpointInfo> = if state.follow_default_playback {
        QueryDefaultPlaybackEndpoint()
    } else {
        FindActiveEndpointById(&saved.device_id_wide, saved.device_is_loopback)
            .or_else(QueryDefaultPlaybackEndpoint)
    };

    if let Some(ep) = initial_ep {
        SelectAudioEndpoint(hwnd, state, ep);
    } else {
        UpdateWindowTitle(hwnd, state);
    }

    if state.idle_dim_enabled && !HasLiveAudioSignal() {
        let _ = unsafe { SetTimer(hwnd, IDLE_DIM_TIMER_ID, IDLE_DIM_TIMEOUT_MS, None) };
    }
}

pub fn RunApplication() {
    let profile: ActiveProfile = ParseActiveProfile();
    let Some(mut profile_guard) = AcquireProfileGuard(&profile) else {
        return;
    };

    let com_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _      = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let     h_instance: HINSTANCE              = unsafe { GetModuleHandleW(null()) };
    let mut class_buf:  [u16; PROFILE_CLASS_CAP] = [0u16; PROFILE_CLASS_CAP];
    BuildProfileClassName(&profile, &mut class_buf);
    let     tb_msg:     u32                    = unsafe { RegisterWindowMessageW(wide_ptr!("TaskbarCreated")) };
    let mut icons:      AppIcons               = CreateAppIcons();

    if !h_instance.is_null() && RegisterWindowClass(h_instance, class_buf.as_ptr(), &icons) {
        let     saved:          SavedSettings = LoadSettings(&profile);
        let mut app_state:      AppState      = InitAppState(&saved, profile, icons.small, tb_msg);
        let     style:          u32           = ActiveWindowStyle(saved.is_borderless);
        let     (win_w, win_h): (i32, i32)    = ComputeOuterWindowSize(saved.client_w_px, saved.client_h_px, saved.is_borderless);
        let     pos_x:          i32           = if saved.has_pos { saved.pos_x_px } else { CW_USEDEFAULT };
        let     pos_y:          i32           = if saved.has_pos { saved.pos_y_px } else { CW_USEDEFAULT };

        let hwnd: HWND = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE,
                class_buf.as_ptr(),
                wide_ptr!("VUMeter - Initializing..."),
                style,
                pos_x,
                pos_y,
                win_w,
                win_h,
                null_mut(),
                null_mut(),
                h_instance,
                (&mut app_state as *mut AppState).cast::<c_void>(),
            )
        };

        if !hwnd.is_null() {
            RestoreInitialWindowOptions(hwnd, &mut app_state, &saved);

            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = UpdateWindow(hwnd);
            }

            RunEventLoop(hwnd, &mut app_state);
            DestroyMenuHelpWindow(&mut app_state.menu_help);
            RemoveTrayIcon(hwnd);
            StopDeviceWatcher(&mut app_state.watcher);
            StopAudioStream(&mut app_state.audio);
        }
    }

    DestroyAppIcons(&mut icons);
    ReleaseProfileGuard(&mut profile_guard);

    if com_hr.is_ok() {
        unsafe { CoUninitialize() };
    }
}