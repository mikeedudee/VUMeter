#![allow(dead_code)]

use core::f64::consts::PI;

pub const DSP_FLAG_MID_SIDE:   u32 = 1 << 0;
pub const DSP_FLAG_TRUE_PEAK:  u32 = 1 << 1;
pub const DSP_FLAG_LUFS:       u32 = 1 << 2;
pub const DSP_FLAG_PHASE_CORR: u32 = 1 << 3;

const INV_SQRT_2_F32:       f32   = 0.707_106_78;
const TRIM_BYPASS_EPS:      f32   = 1.0e-5;
const ENERGY_RING_SLOTS:    usize = 8;
const TP_TAPS_PER_PHASE:    usize = 12;
const TP_RING_CAP:          usize = 16;
const TP_RING_MASK:         usize = TP_RING_CAP - 1;
const LUFS_SHORT_SLOTS:     usize = 60;
const LUFS_MOMENTARY_SLOTS: usize = 8;
const LUFS_BLOCK_HZ:        u32   = 20;
const LUFS_OFFSET_DB:       f64   = -0.691;
const LUFS_FLOOR_DB:        f32   = -120.0;
const LUFS_CEIL_DB:         f32   = 12.0;
const LUFS_ENERGY_EPS:      f64   = 1.0e-12;
const PHASE_TAU_SEC:        f64   = 0.150;
const PHASE_ENERGY_EPS:     f64   = 1.0e-10;
const EPSILON_F64:          f64   = 1.0e-12;

#[derive(Clone, Copy)]
pub struct DspPacketOutput {
    pub left_rms_lin:        f32,
    pub right_rms_lin:       f32,
    pub left_smooth_lin:     f32,
    pub right_smooth_lin:    f32,
    pub left_peak_lin:       f32,
    pub right_peak_lin:      f32,
    pub left_true_peak_lin:  f32,
    pub right_true_peak_lin: f32,
    pub lufs_m_l_db:         f32,
    pub lufs_m_r_db:         f32,
    pub lufs_s_l_db:         f32,
    pub lufs_s_r_db:         f32,
    pub lufs_stereo_m_db:    f32,
    pub lufs_stereo_s_db:    f32,
    pub phase_corr:          f32,
}

pub fn ZeroDspOutput() -> DspPacketOutput {
    DspPacketOutput {
        left_rms_lin:        0.0,
        right_rms_lin:       0.0,
        left_smooth_lin:     0.0,
        right_smooth_lin:    0.0,
        left_peak_lin:       0.0,
        right_peak_lin:      0.0,
        left_true_peak_lin:  0.0,
        right_true_peak_lin: 0.0,
        lufs_m_l_db:         LUFS_FLOOR_DB,
        lufs_m_r_db:         LUFS_FLOOR_DB,
        lufs_s_l_db:         LUFS_FLOOR_DB,
        lufs_s_r_db:         LUFS_FLOOR_DB,
        lufs_stereo_m_db:    LUFS_FLOOR_DB,
        lufs_stereo_s_db:    LUFS_FLOOR_DB,
        phase_corr:          0.0,
    }
}

struct EnergyRing {
    sq_l: [f32; ENERGY_RING_SLOTS],
    sq_r: [f32; ENERGY_RING_SLOTS],
    head: usize,
}

impl EnergyRing {
    fn New() -> Self {
        Self {
            sq_l: [0.0; ENERGY_RING_SLOTS],
            sq_r: [0.0; ENERGY_RING_SLOTS],
            head: 0,
        }
    }

    fn Reset(&mut self) {
        for idx in 0..ENERGY_RING_SLOTS {
            self.sq_l[idx] = 0.0;
            self.sq_r[idx] = 0.0;
        }
        self.head = 0;
    }

    fn PushAndAverage(&mut self, l_rms: f32, r_rms: f32) -> (f32, f32) {
        self.sq_l[self.head] = l_rms * l_rms;
        self.sq_r[self.head] = r_rms * r_rms;
        self.head            = (self.head + 1) % ENERGY_RING_SLOTS;

        let mut sum_l: f32 = 0.0;
        let mut sum_r: f32 = 0.0;
        for idx in 0..ENERGY_RING_SLOTS {
            sum_l += self.sq_l[idx];
            sum_r += self.sq_r[idx];
        }

        let inv_n: f32 = 1.0 / (ENERGY_RING_SLOTS as f32);
        ((sum_l * inv_n).sqrt(), (sum_r * inv_n).sqrt())
    }
}

struct TruePeakChannel {
    hist: [f32; TP_RING_CAP],
    head: usize,
}

impl TruePeakChannel {
    fn New() -> Self {
        Self { hist: [0.0; TP_RING_CAP], head: 0 }
    }

    fn Reset(&mut self) {
        for idx in 0..TP_RING_CAP {
            self.hist[idx] = 0.0;
        }
        self.head = 0;
    }

    #[inline]
    fn ProcessSample(&mut self, sample: f32, coeffs: &[[f32; TP_TAPS_PER_PHASE]; 3]) -> f32 {
        self.hist[self.head] = sample;
        self.head            = (self.head + 1) & TP_RING_MASK;

        let     base_idx: usize = (self.head + 4) & TP_RING_MASK;
        let mut max_abs:  f32   = self.hist[(base_idx + 5) & TP_RING_MASK].abs();

        for phase_idx in 0..3 {
            let mut acc: f32 = 0.0;
            for tap_idx in 0..TP_TAPS_PER_PHASE {
                acc += self.hist[(base_idx + tap_idx) & TP_RING_MASK] * coeffs[phase_idx][tap_idx];
            }
            let cand: f32 = acc.abs();
            if cand > max_abs {
                max_abs = cand;
            }
        }

        max_abs
    }
}

fn BuildPolyphaseTruePeakCoeffs() -> [[f32; TP_TAPS_PER_PHASE]; 3] {
    let mut table:  [[f32; TP_TAPS_PER_PHASE]; 3] = [[0.0; TP_TAPS_PER_PHASE]; 3];
    let     deltas: [f64; 3]                      = [0.25, 0.50, 0.75];

    for phase_idx in 0..3 {
        let     delta:   f64                      = deltas[phase_idx];
        let mut raw:     [f64; TP_TAPS_PER_PHASE] = [0.0; TP_TAPS_PER_PHASE];
        let mut sum_val: f64                      = 0.0;

        for tap_idx in 0..TP_TAPS_PER_PHASE {
            let d:    f64 = (tap_idx as f64) - (5.0 + delta);
            let sinc: f64 = if d.abs() < EPSILON_F64 {
                1.0
            } else {
                let x: f64 = PI * d;
                x.sin() / x
            };

            let u:   f64 = (d + 6.0) / (TP_TAPS_PER_PHASE as f64);
            let win: f64 = 0.35875
                - (0.48829 * (2.0 * PI * u).cos())
                + (0.14128 * (4.0 * PI * u).cos())
                - (0.01168 * (6.0 * PI * u).cos());

            raw[tap_idx] = sinc * win;
            sum_val     += raw[tap_idx];
        }

        let inv_sum: f64 = if sum_val.abs() > EPSILON_F64 { 1.0 / sum_val } else { 1.0 };
        for tap_idx in 0..TP_TAPS_PER_PHASE {
            table[phase_idx][tap_idx] = (raw[tap_idx] * inv_sum) as f32;
        }
    }

    table
}

#[derive(Clone, Copy)]
struct BiquadCoeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

#[derive(Clone, Copy)]
struct BiquadState {
    z1: f64,
    z2: f64,
}

impl BiquadState {
    fn New() -> Self {
        Self { z1: 0.0, z2: 0.0 }
    }

    fn Reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn Step(&mut self, x: f64, c: &BiquadCoeffs) -> f64 {
        let y: f64 = (c.b0 * x) + self.z1;
        self.z1    = (c.b1 * x) - (c.a1 * y) + self.z2;
        self.z2    = (c.b2 * x) - (c.a2 * y);
        y
    }
}

fn DesignKWeightShelf(sample_rate_hz: f64) -> BiquadCoeffs {
    let f0_hz:   f64 = 1681.974_450_955_533;
    let q_val:   f64 = 0.707_175_236_955_419_6;
    let gain_db: f64 = 3.999_843_853_973_347;

    let fs_safe: f64 = sample_rate_hz.max(8000.0);
    let k:       f64 = (PI * f0_hz / fs_safe).tan();
    let k_sq:    f64 = k * k;
    let v_h:     f64 = 10.0_f64.powf(gain_db / 20.0);
    let v_b:     f64 = v_h.powf(0.499_666_774_154_541_6);
    let a0:      f64 = 1.0 + (k / q_val) + k_sq;
    let inv_a0:  f64 = 1.0 / a0;

    BiquadCoeffs {
        b0: (v_h + (v_b * k / q_val) + k_sq) * inv_a0,
        b1: 2.0 * (k_sq - v_h) * inv_a0,
        b2: (v_h - (v_b * k / q_val) + k_sq) * inv_a0,
        a1: 2.0 * (k_sq - 1.0) * inv_a0,
        a2: (1.0 - (k / q_val) + k_sq) * inv_a0,
    }
}

fn DesignKWeightHighPass(sample_rate_hz: f64) -> BiquadCoeffs {
    let f0_hz:   f64 = 38.135_470_876_024_44;
    let q_val:   f64 = 0.500_327_037_323_877_3;
    let fs_safe: f64 = sample_rate_hz.max(8000.0);
    let k:       f64 = (PI * f0_hz / fs_safe).tan();
    let k_sq:    f64 = k * k;
    let inv_a0:  f64 = 1.0 / (1.0 + (k / q_val) + k_sq);

    BiquadCoeffs {
        b0: 1.0,
        b1: -2.0,
        b2: 1.0,
        a1: 2.0 * (k_sq - 1.0) * inv_a0,
        a2: (1.0 - (k / q_val) + k_sq) * inv_a0,
    }
}

fn MeanSquareToLufsDb(energy: f64) -> f32 {
    if energy <= LUFS_ENERGY_EPS {
        return LUFS_FLOOR_DB;
    }
    (LUFS_OFFSET_DB + (10.0 * energy.log10())).clamp(LUFS_FLOOR_DB as f64, LUFS_CEIL_DB as f64) as f32
}

struct LufsAnalyzer {
    shelf_c:           BiquadCoeffs,
    hp_c:              BiquadCoeffs,
    shelf_l:           BiquadState,
    shelf_r:           BiquadState,
    hp_l:              BiquadState,
    hp_r:              BiquadState,
    ring_z_l:          [f64; LUFS_SHORT_SLOTS],
    ring_z_r:          [f64; LUFS_SHORT_SLOTS],
    head:              usize,
    block_len_samples: u32,
    acc_z_l:           f64,
    acc_z_r:           f64,
    acc_count:         u32,
}

impl LufsAnalyzer {
    fn New(sample_rate_hz: u32) -> Self {
        let fs_f64: f64 = (sample_rate_hz.max(8000)) as f64;
        Self {
            shelf_c:           DesignKWeightShelf(fs_f64),
            hp_c:              DesignKWeightHighPass(fs_f64),
            shelf_l:           BiquadState::New(),
            shelf_r:           BiquadState::New(),
            hp_l:              BiquadState::New(),
            hp_r:              BiquadState::New(),
            ring_z_l:          [0.0; LUFS_SHORT_SLOTS],
            ring_z_r:          [0.0; LUFS_SHORT_SLOTS],
            head:              0,
            block_len_samples: (sample_rate_hz / LUFS_BLOCK_HZ).max(1),
            acc_z_l:           0.0,
            acc_z_r:           0.0,
            acc_count:         0,
        }
    }

    fn Reset(&mut self) {
        self.shelf_l.Reset();
        self.shelf_r.Reset();
        self.hp_l.Reset();
        self.hp_r.Reset();
        for idx in 0..LUFS_SHORT_SLOTS {
            self.ring_z_l[idx] = 0.0;
            self.ring_z_r[idx] = 0.0;
        }
        self.head      = 0;
        self.acc_z_l   = 0.0;
        self.acc_z_r   = 0.0;
        self.acc_count = 0;
    }

    #[inline]
    fn PushSample(&mut self, sample_l: f32, sample_r: f32) {
        let s1_l: f64 = self.shelf_l.Step(sample_l as f64, &self.shelf_c);
        let s1_r: f64 = self.shelf_r.Step(sample_r as f64, &self.shelf_c);
        let kw_l: f64 = self.hp_l.Step(s1_l, &self.hp_c);
        let kw_r: f64 = self.hp_r.Step(s1_r, &self.hp_c);

        self.acc_z_l   += kw_l * kw_l;
        self.acc_z_r   += kw_r * kw_r;
        self.acc_count += 1;

        if self.acc_count >= self.block_len_samples {
            let inv_cnt: f64         = 1.0 / (self.acc_count as f64);
            self.ring_z_l[self.head] = self.acc_z_l * inv_cnt;
            self.ring_z_r[self.head] = self.acc_z_r * inv_cnt;
            self.head                = (self.head + 1) % LUFS_SHORT_SLOTS;
            self.acc_z_l             = 0.0;
            self.acc_z_r             = 0.0;
            self.acc_count           = 0;
        }
    }

    fn ComputeWindowMeanSquare(&self, window_slots: usize) -> (f64, f64) {
        let     slots:   usize = window_slots.clamp(1, LUFS_SHORT_SLOTS);
        let     blk_f64: f64   = self.block_len_samples as f64;
        let     frac:    f64   = ((self.acc_count as f64) / blk_f64).clamp(0.0, 1.0);
        let mut sum_l:   f64   = self.acc_z_l / blk_f64;
        let mut sum_r:   f64   = self.acc_z_r / blk_f64;

        for back_idx in 1..slots {
            let slot: usize = (self.head + LUFS_SHORT_SLOTS - back_idx) % LUFS_SHORT_SLOTS;
            sum_l += self.ring_z_l[slot];
            sum_r += self.ring_z_r[slot];
        }

        let tail_slot: usize = (self.head + LUFS_SHORT_SLOTS - slots) % LUFS_SHORT_SLOTS;
        let tail_w:    f64   = 1.0 - frac;
        sum_l += self.ring_z_l[tail_slot] * tail_w;
        sum_r += self.ring_z_r[tail_slot] * tail_w;

        let inv_w: f64 = 1.0 / (slots as f64);
        (sum_l * inv_w, sum_r * inv_w)
    }

    fn ReadLevelsDb(&self) -> (f32, f32, f32, f32, f32, f32) {
        let (m_l, m_r): (f64, f64) = self.ComputeWindowMeanSquare(LUFS_MOMENTARY_SLOTS);
        let (s_l, s_r): (f64, f64) = self.ComputeWindowMeanSquare(LUFS_SHORT_SLOTS);

        (
            MeanSquareToLufsDb(2.0 * m_l),
            MeanSquareToLufsDb(2.0 * m_r),
            MeanSquareToLufsDb(2.0 * s_l),
            MeanSquareToLufsDb(2.0 * s_r),
            MeanSquareToLufsDb(m_l + m_r),
            MeanSquareToLufsDb(s_l + s_r),
        )
    }
}

struct PhaseEstimator {
    ema_lr: f64,
    ema_ll: f64,
    ema_rr: f64,
    corr:   f32,
}

impl PhaseEstimator {
    fn New() -> Self {
        Self { ema_lr: 0.0, ema_ll: 0.0, ema_rr: 0.0, corr: 0.0 }
    }

    fn Reset(&mut self) {
        self.ema_lr = 0.0;
        self.ema_ll = 0.0;
        self.ema_rr = 0.0;
        self.corr   = 0.0;
    }

    fn UpdatePacket(&mut self, sum_lr: f64, sum_ll: f64, sum_rr: f64, frame_count: u32, sample_rate_hz: u32) -> f32 {
        let n_f64:  f64 = (frame_count.max(1)) as f64;
        let fs_f64: f64 = (sample_rate_hz.max(8000)) as f64;
        let dt_sec: f64 = n_f64 / fs_f64;
        let alpha:  f64 = 1.0 - (-dt_sec / PHASE_TAU_SEC).exp();
        let inv_n:  f64 = 1.0 / n_f64;

        self.ema_lr += alpha * ((sum_lr * inv_n) - self.ema_lr);
        self.ema_ll += alpha * ((sum_ll * inv_n) - self.ema_ll);
        self.ema_rr += alpha * ((sum_rr * inv_n) - self.ema_rr);

        let denom: f64 = (self.ema_ll * self.ema_rr).sqrt();
        if denom > PHASE_ENERGY_EPS {
            self.corr = (self.ema_lr / denom).clamp(-1.0, 1.0) as f32;
        } else {
            self.corr *= (1.0 - alpha) as f32;
        }

        self.corr
    }
}

struct PacketScratch {
    sum_sq_a:  f64,
    sum_sq_b:  f64,
    sum_lr:    f64,
    sum_ll:    f64,
    sum_rr:    f64,
    peak_a:    f32,
    peak_b:    f32,
    tp_a:      f32,
    tp_b:      f32,
    trim_gain: f32,
    use_trim:  bool,
    use_ms:    bool,
    use_tp:    bool,
    use_lufs:  bool,
    use_phase: bool,
}

pub struct DspProcessor {
    sample_rate_hz: u32,
    prev_flags:     u32,
    energy_ring:    EnergyRing,
    tp_coeffs:      [[f32; TP_TAPS_PER_PHASE]; 3],
    tp_a:           TruePeakChannel,
    tp_b:           TruePeakChannel,
    lufs:           LufsAnalyzer,
    phase:          PhaseEstimator,
    scratch:        PacketScratch,
}

impl DspProcessor {
    pub fn New(sample_rate_hz: u32) -> Self {
        Self {
            sample_rate_hz: sample_rate_hz.max(8000),
            prev_flags:     0,
            energy_ring:    EnergyRing::New(),
            tp_coeffs:      BuildPolyphaseTruePeakCoeffs(),
            tp_a:           TruePeakChannel::New(),
            tp_b:           TruePeakChannel::New(),
            lufs:           LufsAnalyzer::New(sample_rate_hz),
            phase:          PhaseEstimator::New(),
            scratch:        PacketScratch {
                sum_sq_a:  0.0,
                sum_sq_b:  0.0,
                sum_lr:    0.0,
                sum_ll:    0.0,
                sum_rr:    0.0,
                peak_a:    0.0,
                peak_b:    0.0,
                tp_a:      0.0,
                tp_b:      0.0,
                trim_gain: 1.0,
                use_trim:  false,
                use_ms:    false,
                use_tp:    false,
                use_lufs:  false,
                use_phase: false,
            },
        }
    }

    pub fn ResetOnSilence(&mut self) {
        self.energy_ring.Reset();
        self.tp_a.Reset();
        self.tp_b.Reset();
        self.lufs.Reset();
        self.phase.Reset();
    }

    pub fn BeginPacket(&mut self, flags: u32, trim_gain_lin: f32) {
        let changed: u32 = flags ^ self.prev_flags;
        if (changed & (DSP_FLAG_TRUE_PEAK | DSP_FLAG_MID_SIDE)) != 0 {
            self.tp_a.Reset();
            self.tp_b.Reset();
        }
        if (changed & DSP_FLAG_MID_SIDE) != 0 {
            self.energy_ring.Reset();
        }
        if (changed & DSP_FLAG_LUFS) != 0 {
            self.lufs.Reset();
        }
        if (changed & DSP_FLAG_PHASE_CORR) != 0 {
            self.phase.Reset();
        }
        self.prev_flags = flags;

        let clamped_trim: f32 = trim_gain_lin.clamp(0.1, 8.0);

        self.scratch.sum_sq_a  = 0.0;
        self.scratch.sum_sq_b  = 0.0;
        self.scratch.sum_lr    = 0.0;
        self.scratch.sum_ll    = 0.0;
        self.scratch.sum_rr    = 0.0;
        self.scratch.peak_a    = 0.0;
        self.scratch.peak_b    = 0.0;
        self.scratch.tp_a      = 0.0;
        self.scratch.tp_b      = 0.0;
        self.scratch.trim_gain = clamped_trim;
        self.scratch.use_trim  = (clamped_trim - 1.0).abs() > TRIM_BYPASS_EPS;
        self.scratch.use_ms    = (flags & DSP_FLAG_MID_SIDE) != 0;
        self.scratch.use_tp    = (flags & DSP_FLAG_TRUE_PEAK) != 0;
        self.scratch.use_lufs  = (flags & DSP_FLAG_LUFS) != 0;
        self.scratch.use_phase = (flags & DSP_FLAG_PHASE_CORR) != 0;
    }

    #[inline]
    pub fn PushSample(&mut self, raw_l: f32, raw_r: f32) {
        let (in_l, in_r): (f32, f32) = if self.scratch.use_trim {
            (raw_l * self.scratch.trim_gain, raw_r * self.scratch.trim_gain)
        } else {
            (raw_l, raw_r)
        };

        let (ch_a, ch_b): (f32, f32) = if self.scratch.use_ms {
            ((in_l + in_r) * INV_SQRT_2_F32, (in_l - in_r) * INV_SQRT_2_F32)
        } else {
            (in_l, in_r)
        };

        let abs_a: f32 = ch_a.abs();
        let abs_b: f32 = ch_b.abs();
        if abs_a > self.scratch.peak_a { self.scratch.peak_a = abs_a; }
        if abs_b > self.scratch.peak_b { self.scratch.peak_b = abs_b; }

        self.scratch.sum_sq_a += (ch_a as f64) * (ch_a as f64);
        self.scratch.sum_sq_b += (ch_b as f64) * (ch_b as f64);

        if self.scratch.use_tp {
            let tp_a: f32 = self.tp_a.ProcessSample(ch_a, &self.tp_coeffs);
            let tp_b: f32 = self.tp_b.ProcessSample(ch_b, &self.tp_coeffs);
            if tp_a > self.scratch.tp_a { self.scratch.tp_a = tp_a; }
            if tp_b > self.scratch.tp_b { self.scratch.tp_b = tp_b; }
        }

        if self.scratch.use_lufs {
            self.lufs.PushSample(in_l, in_r);
        }

        if self.scratch.use_phase {
            let l64: f64 = in_l as f64;
            let r64: f64 = in_r as f64;
            self.scratch.sum_lr += l64 * r64;
            self.scratch.sum_ll += l64 * l64;
            self.scratch.sum_rr += r64 * r64;
        }
    }

    pub fn FinalizePacket(&mut self, frame_count: u32, is_silent: bool) -> DspPacketOutput {
        let mut out: DspPacketOutput = ZeroDspOutput();
        if frame_count == 0 {
            return out;
        }

        let (rms_a, rms_b): (f32, f32) = if is_silent {
            (0.0, 0.0)
        } else {
            let inv_n: f64 = 1.0 / (frame_count as f64);
            ((self.scratch.sum_sq_a * inv_n).sqrt() as f32, (self.scratch.sum_sq_b * inv_n).sqrt() as f32)
        };

        let (sm_a, sm_b): (f32, f32) = self.energy_ring.PushAndAverage(rms_a, rms_b);

        out.left_rms_lin     = rms_a;
        out.right_rms_lin    = rms_b;
        out.left_smooth_lin  = sm_a;
        out.right_smooth_lin = sm_b;
        out.left_peak_lin    = if is_silent { 0.0 } else { self.scratch.peak_a };
        out.right_peak_lin   = if is_silent { 0.0 } else { self.scratch.peak_b };

        if self.scratch.use_tp && !is_silent {
            out.left_true_peak_lin  = self.scratch.tp_a.max(out.left_peak_lin);
            out.right_true_peak_lin = self.scratch.tp_b.max(out.right_peak_lin);
        } else {
            out.left_true_peak_lin  = out.left_peak_lin;
            out.right_true_peak_lin = out.right_peak_lin;
        }

        if self.scratch.use_lufs {
            let (ml, mr, sl, sr, stm, sts): (f32, f32, f32, f32, f32, f32) = self.lufs.ReadLevelsDb();
            out.lufs_m_l_db      = ml;
            out.lufs_m_r_db      = mr;
            out.lufs_s_l_db      = sl;
            out.lufs_s_r_db      = sr;
            out.lufs_stereo_m_db = stm;
            out.lufs_stereo_s_db = sts;
        }

        if self.scratch.use_phase {
            out.phase_corr = self.phase.UpdatePacket(
                self.scratch.sum_lr,
                self.scratch.sum_ll,
                self.scratch.sum_rr,
                frame_count,
                self.sample_rate_hz,
            );
        }

        out
    }
}