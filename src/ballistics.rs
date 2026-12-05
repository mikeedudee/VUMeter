use crate::audio::AudioSampleSnapshot;
use crate::config::EPSILON_F32;
use crate::scale::{
    DiffDbToScaleNorm, ScalePeakMatchedRefLin, ScaleRange, ScaleZeroNorm, SignalToScaleNorm,
};

pub const CMD_CLIP_THRESH_STD: u32 = 3145;
pub const CMD_CLIP_THRESH_DAC: u32 = 3146;

const VU_DAMPING_ZETA:         f32   = 0.81;
const VU_OMEGA_N_RAD_S:        f32   = 13.50;
const PPM_ATTACK_TAU_SEC:      f32   = 0.010;
const PPM_RELEASE_TAU_SEC:     f32   = 0.450;
const FAST_ATTACK_TAU_SEC:     f32   = 0.004;
const FAST_RELEASE_TAU_SEC:    f32   = 0.160;
const LUFS_SMOOTH_TAU_SEC:     f32   = 0.045;
const NUM_RELEASE_TAU_SEC:     f32   = 0.120;
const GHOST_HOLD_SEC:          f32   = 1.00;
const GHOST_FALL_RATE_PER_SEC: f32   = 0.55;
const REDLINE_ON_MARGIN:       f32   = 0.0015;
const REDLINE_OFF_MARGIN:      f32   = 0.0050;
const LED_WARN_STD_LIN:        f32   = 0.891_250_9;
const LED_CLIP_STD_LIN:        f32   = 0.999_000_0;
const LED_WARN_DAC_LIN:        f32   = 0.794_328_2;
const LED_CLIP_DAC_LIN:        f32   = 0.966_050_9;
const LED_WARN_HOLD_SEC:       f32   = 0.35;
const NUMERIC_FLOOR_DB:        f32   = -100.0;
const NUMERIC_CEIL_DB:         f32   = 12.0;
const MAX_SUBSTEP_SEC:         f32   = 0.002;
const MAX_SUBSTEPS:            usize = 25;
const REST_POS_THRESH:         f32   = 0.0005;
const REST_VEL_THRESH:         f32   = 0.0010;
const PHASE_ACTIVE_THRESH:     f32   = 0.005;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BallisticsMode {
    AnsiVu       = 0,
    BroadcastPpm = 1,
    FastPeak     = 2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DetectorMode {
    DirectRms   = 0,
    SmoothedRms = 1,
    PeakMatched = 2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReferenceLevel {
    Neg18Dbfs = 0,
    Neg14Dbfs = 1,
    Neg12Dbfs = 2,
    Neg6Dbfs  = 3,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MeterMode {
    Standard      = 0,
    LufsMomentary = 1,
    LufsShortTerm = 2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LedSourceMode {
    Hybrid      = 0,
    Redline     = 1,
    DigitalClip = 2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClipThresholdPreset {
    Standard = 0,
    DacSafe  = 1,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClipLedState {
    Off         = 0,
    WarnAmber   = 1,
    ClipLatched = 2,
}

#[derive(Clone, Copy)]
pub struct NeedleChannel {
    pub pos_norm:       f32,
    pub vel_norm:       f32,
    pub prev_norm:      f32,
    pub ghost_pos_norm: f32,
    pub ghost_hold_sec: f32,
    pub warn_hold_sec:  f32,
    pub is_redline_on:  bool,
    pub clip_latched:   bool,
    pub led_state:      ClipLedState,
    pub live_db:        f32,
    pub peak_hold_db:   f32,
}

pub struct BallisticsState {
    pub left:             NeedleChannel,
    pub right:            NeedleChannel,
    pub mode:             BallisticsMode,
    pub detector:         DetectorMode,
    pub reference:        ReferenceLevel,
    pub scale_range:      ScaleRange,
    pub meter_mode:       MeterMode,
    pub led_source:       LedSourceMode,
    pub clip_thresh:      ClipThresholdPreset,
    pub use_true_peak:    bool,
    pub show_clip_led:    bool,
    pub show_ghost:       bool,
    pub show_phase_strip: bool,
    pub show_numeric:     bool,
    pub phase_corr:       f32,
}

pub fn InitBallistics(
    mode:             BallisticsMode,
    detector:         DetectorMode,
    reference:        ReferenceLevel,
    scale_range:      ScaleRange,
    meter_mode:       MeterMode,
    led_source:       LedSourceMode,
    clip_thresh:      ClipThresholdPreset,
    use_true_peak:    bool,
    show_clip_led:    bool,
    show_ghost:       bool,
    show_phase_strip: bool,
    show_numeric:     bool,
) -> BallisticsState {
    let rest: NeedleChannel = NeedleChannel {
        pos_norm:       0.0,
        vel_norm:       0.0,
        prev_norm:      0.0,
        ghost_pos_norm: 0.0,
        ghost_hold_sec: 0.0,
        warn_hold_sec:  0.0,
        is_redline_on:  false,
        clip_latched:   false,
        led_state:      ClipLedState::Off,
        live_db:        NUMERIC_FLOOR_DB,
        peak_hold_db:   NUMERIC_FLOOR_DB,
    };

    BallisticsState {
        left: rest,
        right: rest,
        mode,
        detector,
        reference,
        scale_range,
        meter_mode,
        led_source,
        clip_thresh,
        use_true_peak,
        show_clip_led,
        show_ghost,
        show_phase_strip,
        show_numeric,
        phase_corr: 0.0,
    }
}

pub fn ResetClipAndPeakLatches(state: &mut BallisticsState) {
    state.left.clip_latched    = false;
    state.right.clip_latched   = false;
    state.left.is_redline_on   = false;
    state.right.is_redline_on  = false;
    state.left.warn_hold_sec   = 0.0;
    state.right.warn_hold_sec  = 0.0;
    state.left.led_state       = ClipLedState::Off;
    state.right.led_state      = ClipLedState::Off;
    state.left.ghost_pos_norm  = 0.0;
    state.right.ghost_pos_norm = 0.0;
    state.left.ghost_hold_sec  = 0.0;
    state.right.ghost_hold_sec = 0.0;
    state.left.peak_hold_db    = NUMERIC_FLOOR_DB;
    state.right.peak_hold_db   = NUMERIC_FLOOR_DB;
}

fn LinearToDbfs(lin: f32) -> f32 {
    if lin <= 1.0e-5 {
        return NUMERIC_FLOOR_DB;
    }
    (20.0 * lin.log10()).clamp(NUMERIC_FLOOR_DB, NUMERIC_CEIL_DB)
}

fn ReferenceLinearRms(level: ReferenceLevel) -> f32 {
    match level {
        ReferenceLevel::Neg18Dbfs => 0.125_892_5,
        ReferenceLevel::Neg14Dbfs => 0.199_526_2,
        ReferenceLevel::Neg12Dbfs => 0.251_188_6,
        ReferenceLevel::Neg6Dbfs  => 0.501_187_2,
    }
}

fn ReferenceLevelDb(level: ReferenceLevel) -> f32 {
    match level {
        ReferenceLevel::Neg18Dbfs => -18.0,
        ReferenceLevel::Neg14Dbfs => -14.0,
        ReferenceLevel::Neg12Dbfs => -12.0,
        ReferenceLevel::Neg6Dbfs  => -6.0,
    }
}

fn ResolveClipThresholds(preset: ClipThresholdPreset) -> (f32, f32) {
    match preset {
        ClipThresholdPreset::Standard => (LED_WARN_STD_LIN, LED_CLIP_STD_LIN),
        ClipThresholdPreset::DacSafe  => (LED_WARN_DAC_LIN, LED_CLIP_DAC_LIN),
    }
}

fn StepVuChannel(ch: &mut NeedleChannel, target_norm: f32, dt_sec: f32) {
    let clamped_dt: f32   = dt_sec.clamp(0.0005, 0.050);
    let raw_steps:  usize = ((clamped_dt / MAX_SUBSTEP_SEC).ceil() as usize).clamp(1, MAX_SUBSTEPS);
    let sub_dt_sec: f32   = clamped_dt / (raw_steps as f32);
    let omega_sq:   f32   = VU_OMEGA_N_RAD_S * VU_OMEGA_N_RAD_S;
    let damp_coeff: f32   = 2.0 * VU_DAMPING_ZETA * VU_OMEGA_N_RAD_S;

    for _ in 0..raw_steps {
        let accel: f32 = (omega_sq * (target_norm - ch.pos_norm)) - (damp_coeff * ch.vel_norm);
        ch.vel_norm += accel * sub_dt_sec;
        ch.pos_norm += ch.vel_norm * sub_dt_sec;

        if ch.pos_norm < 0.0 {
            ch.pos_norm = 0.0;
            if ch.vel_norm < 0.0 { ch.vel_norm = 0.0; }
        } else if ch.pos_norm > 1.0 {
            ch.pos_norm = 1.0;
            if ch.vel_norm > 0.0 { ch.vel_norm = 0.0; }
        }
    }
}

fn StepExpChannel(
    ch:              &mut NeedleChannel,
    target_norm:     f32,
    dt_sec:          f32,
    attack_tau_sec:  f32,
    release_tau_sec: f32,
) {
    let clamped_dt: f32 = dt_sec.clamp(0.0005, 0.050);
    let tau_sec:    f32 = if target_norm > ch.pos_norm { attack_tau_sec } else { release_tau_sec };
    let coeff:      f32 = 1.0 - (-clamped_dt / tau_sec).exp();

    ch.pos_norm = (ch.pos_norm + ((target_norm - ch.pos_norm) * coeff)).clamp(0.0, 1.0);
    ch.vel_norm = 0.0;
}

fn StepGhostChannel(ch: &mut NeedleChannel, peak_target: f32, dt_sec: f32, enabled: bool) {
    if !enabled {
        ch.ghost_pos_norm = 0.0;
        ch.ghost_hold_sec = 0.0;
        return;
    }

    let clamped_dt: f32 = dt_sec.clamp(0.0005, 0.050);
    let peak_norm:  f32 = peak_target.max(ch.pos_norm).clamp(0.0, 1.0);

    if peak_norm >= ch.ghost_pos_norm {
        ch.ghost_pos_norm = peak_norm;
        ch.ghost_hold_sec = GHOST_HOLD_SEC;
    } else if ch.ghost_hold_sec > 0.0 {
        ch.ghost_hold_sec = (ch.ghost_hold_sec - clamped_dt).max(0.0);
    } else {
        ch.ghost_pos_norm = (ch.ghost_pos_norm - (GHOST_FALL_RATE_PER_SEC * clamped_dt))
            .max(peak_norm)
            .max(0.0);
    }
}

fn StepClipLed(
    ch:          &mut NeedleChannel,
    peak_lin:    f32,
    dt_sec:      f32,
    enabled:     bool,
    led_source:  LedSourceMode,
    clip_thresh: ClipThresholdPreset,
    zero_norm:   f32,
) {
    if !enabled {
        ch.is_redline_on = false;
        ch.warn_hold_sec = 0.0;
        ch.clip_latched  = false;
        ch.led_state     = ClipLedState::Off;
        return;
    }

    let clamped_dt:       f32        = dt_sec.clamp(0.0005, 0.050);
    let redline_on_norm:  f32        = zero_norm - REDLINE_ON_MARGIN;
    let redline_off_norm: f32        = zero_norm - REDLINE_OFF_MARGIN;
    let (warn_lin, clip_lin): (f32, f32) = ResolveClipThresholds(clip_thresh);

    if ch.is_redline_on {
        if ch.pos_norm < redline_off_norm {
            ch.is_redline_on = false;
        }
    } else if ch.pos_norm >= redline_on_norm {
        ch.is_redline_on = true;
    }

    if led_source != LedSourceMode::Redline && peak_lin >= clip_lin {
        ch.clip_latched = true;
    }

    if led_source == LedSourceMode::DigitalClip {
        if peak_lin >= warn_lin {
            ch.warn_hold_sec = LED_WARN_HOLD_SEC;
        } else if ch.warn_hold_sec > 0.0 {
            ch.warn_hold_sec = (ch.warn_hold_sec - clamped_dt).max(0.0);
        }
    } else {
        ch.warn_hold_sec = 0.0;
    }

    ch.led_state = match led_source {
        LedSourceMode::Hybrid => {
            if ch.clip_latched {
                ClipLedState::ClipLatched
            } else if ch.is_redline_on {
                ClipLedState::WarnAmber
            } else {
                ClipLedState::Off
            }
        }
        LedSourceMode::Redline => {
            if ch.is_redline_on {
                ClipLedState::ClipLatched
            } else {
                ClipLedState::Off
            }
        }
        LedSourceMode::DigitalClip => {
            if ch.clip_latched {
                ClipLedState::ClipLatched
            } else if ch.warn_hold_sec > 0.0 {
                ClipLedState::WarnAmber
            } else {
                ClipLedState::Off
            }
        }
    };
}

fn StepNumericChannel(
    ch:         &mut NeedleChannel,
    live_in_db: f32,
    peak_lin:   f32,
    dt_sec:     f32,
    is_lufs:    bool,
) {
    let clamped_dt: f32 = dt_sec.clamp(0.0005, 0.050);
    let target_db:  f32 = live_in_db.clamp(NUMERIC_FLOOR_DB, NUMERIC_CEIL_DB);

    if is_lufs || target_db >= ch.live_db {
        ch.live_db = target_db;
    } else {
        let coeff: f32 = 1.0 - (-clamped_dt / NUM_RELEASE_TAU_SEC).exp();
        ch.live_db = (ch.live_db + ((target_db - ch.live_db) * coeff)).clamp(NUMERIC_FLOOR_DB, NUMERIC_CEIL_DB);
    }

    let pk_db: f32 = LinearToDbfs(peak_lin);
    if pk_db > ch.peak_hold_db {
        ch.peak_hold_db = pk_db;
    }
}

fn ResolveTargets(state: &BallisticsState, snap: &AudioSampleSnapshot, peak_l: f32, peak_r: f32) -> (f32, f32) {
    let ref_db: f32 = ReferenceLevelDb(state.reference);
    match state.meter_mode {
        MeterMode::LufsMomentary => (
            DiffDbToScaleNorm(state.scale_range, snap.lufs_m_l_db - ref_db),
            DiffDbToScaleNorm(state.scale_range, snap.lufs_m_r_db - ref_db),
        ),
        MeterMode::LufsShortTerm => (
            DiffDbToScaleNorm(state.scale_range, snap.lufs_s_l_db - ref_db),
            DiffDbToScaleNorm(state.scale_range, snap.lufs_s_r_db - ref_db),
        ),
        MeterMode::Standard => {
            let (in_l, in_r, ref_lin): (f32, f32, f32) = match state.detector {
                DetectorMode::DirectRms   => (snap.left_rms_lin,    snap.right_rms_lin,    ReferenceLinearRms(state.reference)),
                DetectorMode::SmoothedRms => (snap.left_smooth_lin, snap.right_smooth_lin, ReferenceLinearRms(state.reference)),
                DetectorMode::PeakMatched => (peak_l,               peak_r,                ScalePeakMatchedRefLin(state.scale_range)),
            };
            (
                SignalToScaleNorm(state.scale_range, in_l, ref_lin),
                SignalToScaleNorm(state.scale_range, in_r, ref_lin),
            )
        }
    }
}

pub fn StepBallistics(
    state:  &mut BallisticsState,
    snap:   &AudioSampleSnapshot,
    dt_sec: f32,
) -> bool {
    let peak_l:    f32 = if state.use_true_peak { snap.left_true_peak_lin } else { snap.left_peak_lin };
    let peak_r:    f32 = if state.use_true_peak { snap.right_true_peak_lin } else { snap.right_peak_lin };
    let zero_norm: f32 = ScaleZeroNorm(state.scale_range);

    let (target_left, target_right): (f32, f32) = ResolveTargets(state, snap, peak_l, peak_r);

    state.left.prev_norm  = state.left.pos_norm;
    state.right.prev_norm = state.right.pos_norm;

    if state.meter_mode != MeterMode::Standard {
        StepExpChannel(&mut state.left,  target_left,  dt_sec, LUFS_SMOOTH_TAU_SEC, LUFS_SMOOTH_TAU_SEC);
        StepExpChannel(&mut state.right, target_right, dt_sec, LUFS_SMOOTH_TAU_SEC, LUFS_SMOOTH_TAU_SEC);
    } else {
        match state.mode {
            BallisticsMode::AnsiVu => {
                StepVuChannel(&mut state.left,  target_left,  dt_sec);
                StepVuChannel(&mut state.right, target_right, dt_sec);
            }
            BallisticsMode::BroadcastPpm => {
                StepExpChannel(&mut state.left,  target_left,  dt_sec, PPM_ATTACK_TAU_SEC, PPM_RELEASE_TAU_SEC);
                StepExpChannel(&mut state.right, target_right, dt_sec, PPM_ATTACK_TAU_SEC, PPM_RELEASE_TAU_SEC);
            }
            BallisticsMode::FastPeak => {
                StepExpChannel(&mut state.left,  target_left,  dt_sec, FAST_ATTACK_TAU_SEC, FAST_RELEASE_TAU_SEC);
                StepExpChannel(&mut state.right, target_right, dt_sec, FAST_ATTACK_TAU_SEC, FAST_RELEASE_TAU_SEC);
            }
        }
    }

    StepGhostChannel(&mut state.left,  target_left,  dt_sec, state.show_ghost);
    StepGhostChannel(&mut state.right, target_right, dt_sec, state.show_ghost);
    StepClipLed(&mut state.left,  peak_l, dt_sec, state.show_clip_led, state.led_source, state.clip_thresh, zero_norm);
    StepClipLed(&mut state.right, peak_r, dt_sec, state.show_clip_led, state.led_source, state.clip_thresh, zero_norm);

    if state.show_numeric {
        let is_lufs: bool = state.meter_mode != MeterMode::Standard;
        let (live_l, live_r): (f32, f32) = match state.meter_mode {
            MeterMode::LufsMomentary => (snap.lufs_m_l_db, snap.lufs_m_r_db),
            MeterMode::LufsShortTerm => (snap.lufs_s_l_db, snap.lufs_s_r_db),
            MeterMode::Standard => match state.detector {
                DetectorMode::DirectRms   => (LinearToDbfs(snap.left_rms_lin),    LinearToDbfs(snap.right_rms_lin)),
                DetectorMode::SmoothedRms => (LinearToDbfs(snap.left_smooth_lin), LinearToDbfs(snap.right_smooth_lin)),
                DetectorMode::PeakMatched => (LinearToDbfs(peak_l),               LinearToDbfs(peak_r)),
            },
        };
        StepNumericChannel(&mut state.left,  live_l, peak_l, dt_sec, is_lufs);
        StepNumericChannel(&mut state.right, live_r, peak_r, dt_sec, is_lufs);
    }

    state.phase_corr = if state.show_phase_strip { snap.phase_corr.clamp(-1.0, 1.0) } else { 0.0 };

    let left_moving:  bool = target_left > REST_POS_THRESH
        || state.left.pos_norm > REST_POS_THRESH
        || state.left.vel_norm.abs() > REST_VEL_THRESH;
    let right_moving: bool = target_right > REST_POS_THRESH
        || state.right.pos_norm > REST_POS_THRESH
        || state.right.vel_norm.abs() > REST_VEL_THRESH;

    if !left_moving {
        state.left.pos_norm = 0.0;
        state.left.vel_norm = 0.0;
    }
    if !right_moving {
        state.right.pos_norm = 0.0;
        state.right.vel_norm = 0.0;
    }

    let ghost_active: bool = state.show_ghost
        && (state.left.ghost_pos_norm > REST_POS_THRESH || state.right.ghost_pos_norm > REST_POS_THRESH);
    let warn_active:  bool = state.show_clip_led
        && state.led_source == LedSourceMode::DigitalClip
        && (state.left.warn_hold_sec > EPSILON_F32 || state.right.warn_hold_sec > EPSILON_F32);
    let phase_active: bool = state.show_phase_strip && state.phase_corr.abs() > PHASE_ACTIVE_THRESH;
    let num_active:   bool = state.show_numeric
        && (state.left.live_db > (NUMERIC_FLOOR_DB + 0.5) || state.right.live_db > (NUMERIC_FLOOR_DB + 0.5));

    left_moving || right_moving || ghost_active || warn_active || phase_active || num_active
}