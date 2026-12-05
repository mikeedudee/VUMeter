use core::ptr::null_mut;
use std::time::Instant;

use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

use crate::audio::{AudioEngine, InitAudioEngine};
use crate::ballistics::{BallisticsState, ClipLedState, InitBallistics, MeterMode};
use crate::config::{DialTheme, LayoutMode, OpacityPreset};
use crate::device_watch::{DeviceWatcher, InitDeviceWatcher};
use crate::dsp::{DSP_FLAG_LUFS, DSP_FLAG_MID_SIDE, DSP_FLAG_PHASE_CORR, DSP_FLAG_TRUE_PEAK};
use crate::framebuffer::{InitSurfacePair, SurfacePair};
use crate::menu::ActiveMenuSession;
use crate::menu_help::{InitMenuHelpWindow, MenuHelpWindow};
use crate::persist::SavedSettings;
use crate::profile::{ActiveProfile, TrimPreset};

pub struct AppState {
    pub surfaces:                SurfacePair,
    pub audio:                   AudioEngine,
    pub watcher:                 DeviceWatcher,
    pub ballistics:              BallisticsState,
    pub profile:                 ActiveProfile,
    pub menu_help:               MenuHelpWindow,
    pub active_menu:             *const ActiveMenuSession,
    pub input_trim:              TrimPreset,
    pub idle_dim_enabled:        bool,
    pub is_idle_dimmed:          bool,
    pub dim_amount:              f32,
    pub last_rendered_dim:       f32,
    pub follow_default_playback: bool,
    pub is_mid_side:             bool,
    pub layout_mode:             LayoutMode,
    pub active_size_idx:         Option<usize>,
    pub is_always_on_top:        bool,
    pub is_borderless:           bool,
    pub show_tray_icon:          bool,
    pub minimize_to_tray:        bool,
    pub hide_taskbar:            bool,
    pub is_click_through:        bool,
    pub hotkey_label:            &'static str,
    pub is_window_visible:       bool,
    pub tray_icon:               HICON,
    pub taskbar_created_msg:     u32,
    pub opacity:                 OpacityPreset,
    pub theme:                   DialTheme,
    pub last_frame_time:         Instant,
    pub last_numeric_time:       Instant,
    pub last_rendered_l:         f32,
    pub last_rendered_r:         f32,
    pub last_rendered_ghost_l:   f32,
    pub last_rendered_ghost_r:   f32,
    pub last_rendered_led_l:     ClipLedState,
    pub last_rendered_led_r:     ClipLedState,
    pub last_rendered_phase:     f32,
    pub disp_live_l_tdb:         i32,
    pub disp_live_r_tdb:         i32,
    pub disp_peak_l_tdb:         i32,
    pub disp_peak_r_tdb:         i32,
    pub last_rendered_live_l:    i32,
    pub last_rendered_live_r:    i32,
    pub last_rendered_peak_l:    i32,
    pub last_rendered_peak_r:    i32,
    pub force_redraw:            bool,
    pub is_animating:            bool,
    pub is_in_sizemove:          bool,
    pub did_resize_in_drag:      bool,
    pub modal_depth:             u32,
    pub lbtn_down:               bool,
    pub lbtn_start_x_px:         i32,
    pub lbtn_start_y_px:         i32,
}

pub fn InitAppState(
    saved:               &SavedSettings,
    profile:             ActiveProfile,
    tray_icon:           HICON,
    taskbar_created_msg: u32,
) -> AppState {
    let now: Instant = Instant::now();
    AppState {
        surfaces:                InitSurfacePair(),
        audio:                   InitAudioEngine(),
        watcher:                 InitDeviceWatcher(),
        ballistics:              InitBallistics(
            saved.ballistics_mode,
            saved.detector_mode,
            saved.reference_level,
            saved.scale_range,
            saved.meter_mode,
            saved.led_source,
            saved.clip_thresh,
            saved.use_true_peak,
            saved.show_clip_led,
            saved.show_ghost,
            saved.show_phase_strip,
            saved.show_numeric,
        ),
        profile,
        menu_help:               InitMenuHelpWindow(),
        active_menu:             null_mut(),
        input_trim:              saved.input_trim,
        idle_dim_enabled:        saved.idle_dim_enabled,
        is_idle_dimmed:          false,
        dim_amount:              0.0,
        last_rendered_dim:       -1.0,
        follow_default_playback: saved.follow_default_playback,
        is_mid_side:             saved.is_mid_side,
        layout_mode:             saved.layout_mode,
        active_size_idx:         None,
        is_always_on_top:        saved.is_always_on_top,
        is_borderless:           saved.is_borderless,
        show_tray_icon:          saved.show_tray_icon || saved.hide_taskbar,
        minimize_to_tray:        saved.minimize_to_tray,
        hide_taskbar:            saved.hide_taskbar,
        is_click_through:        false,
        hotkey_label:            "Tray Icon",
        is_window_visible:       true,
        tray_icon,
        taskbar_created_msg,
        opacity:                 saved.opacity,
        theme:                   saved.theme,
        last_frame_time:         now,
        last_numeric_time:       now,
        last_rendered_l:         -1.0,
        last_rendered_r:         -1.0,
        last_rendered_ghost_l:   -1.0,
        last_rendered_ghost_r:   -1.0,
        last_rendered_led_l:     ClipLedState::Off,
        last_rendered_led_r:     ClipLedState::Off,
        last_rendered_phase:     -2.0,
        disp_live_l_tdb:         -1000,
        disp_live_r_tdb:         -1000,
        disp_peak_l_tdb:         -1000,
        disp_peak_r_tdb:         -1000,
        last_rendered_live_l:    -9999,
        last_rendered_live_r:    -9999,
        last_rendered_peak_l:    -9999,
        last_rendered_peak_r:    -9999,
        force_redraw:            true,
        is_animating:            false,
        is_in_sizemove:          false,
        did_resize_in_drag:      false,
        modal_depth:             0,
        lbtn_down:               false,
        lbtn_start_x_px:         0,
        lbtn_start_y_px:         0,
    }
}

pub fn BuildDspFlags(state: &AppState) -> u32 {
    let mut flags: u32 = 0;

    if state.is_mid_side {
        flags |= DSP_FLAG_MID_SIDE;
    }
    if state.ballistics.use_true_peak {
        flags |= DSP_FLAG_TRUE_PEAK;
    }
    if state.ballistics.meter_mode != MeterMode::Standard {
        flags |= DSP_FLAG_LUFS;
    }
    if state.ballistics.show_phase_strip {
        flags |= DSP_FLAG_PHASE_CORR;
    }

    flags
}