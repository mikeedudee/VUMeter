use crate::config::{EPSILON_F32, MAJOR_TICKS, MINOR_TICKS, ZERO_VU_NORM};

pub const CMD_SCALE_CLASSIC:  u32 = 3140;
pub const CMD_SCALE_EXTENDED: u32 = 3141;
pub const CMD_SCALE_DIN:      u32 = 3142;

const EXT_ZERO_NORM:           f32 = 0.760;
const DIN_ZERO_NORM:           f32 = 0.795;
const CLASSIC_PEAK_REF_LIN:    f32 = 0.707_945_8;
const EXTENDED_PEAK_REF_LIN:   f32 = 0.501_187_2;
const DIN_PEAK_REF_LIN:        f32 = 0.562_341_3;
const LOG_FLOOR_LIN:           f32 = 1.0e-5;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScaleRange {
    ClassicVu      = 0,
    ExtendedStudio = 1,
    DinBroadcast   = 2,
}

#[derive(Clone, Copy)]
pub struct ScaleMajorTick {
    pub label:    &'static str,
    pub db_val:   f32,
    pub norm_pos: f32,
    pub is_red:   bool,
}

#[derive(Clone, Copy)]
pub struct ScaleMinorTick {
    pub norm_pos: f32,
    pub is_red:   bool,
}

const EXT_MAJOR_TICKS: [ScaleMajorTick; 10] = [
    ScaleMajorTick { label: "-40", db_val: -40.0, norm_pos: 0.000, is_red: false },
    ScaleMajorTick { label: "30",  db_val: -30.0, norm_pos: 0.125, is_red: false },
    ScaleMajorTick { label: "20",  db_val: -20.0, norm_pos: 0.275, is_red: false },
    ScaleMajorTick { label: "15",  db_val: -15.0, norm_pos: 0.375, is_red: false },
    ScaleMajorTick { label: "10",  db_val: -10.0, norm_pos: 0.490, is_red: false },
    ScaleMajorTick { label: "6",   db_val:  -6.0, norm_pos: 0.595, is_red: false },
    ScaleMajorTick { label: "3",   db_val:  -3.0, norm_pos: 0.678, is_red: false },
    ScaleMajorTick { label: "0",   db_val:   0.0, norm_pos: 0.760, is_red: false },
    ScaleMajorTick { label: "+3",  db_val:   3.0, norm_pos: 0.880, is_red: true  },
    ScaleMajorTick { label: "+6",  db_val:   6.0, norm_pos: 1.000, is_red: true  },
];

const EXT_MINOR_TICKS: [ScaleMinorTick; 13] = [
    ScaleMinorTick { norm_pos: 0.0625, is_red: false },
    ScaleMinorTick { norm_pos: 0.2000, is_red: false },
    ScaleMinorTick { norm_pos: 0.3250, is_red: false },
    ScaleMinorTick { norm_pos: 0.4325, is_red: false },
    ScaleMinorTick { norm_pos: 0.5425, is_red: false },
    ScaleMinorTick { norm_pos: 0.6230, is_red: false },
    ScaleMinorTick { norm_pos: 0.6500, is_red: false },
    ScaleMinorTick { norm_pos: 0.7050, is_red: false },
    ScaleMinorTick { norm_pos: 0.7330, is_red: false },
    ScaleMinorTick { norm_pos: 0.8000, is_red: true  },
    ScaleMinorTick { norm_pos: 0.8400, is_red: true  },
    ScaleMinorTick { norm_pos: 0.9200, is_red: true  },
    ScaleMinorTick { norm_pos: 0.9600, is_red: true  },
];

const DIN_MAJOR_TICKS: [ScaleMajorTick; 8] = [
    ScaleMajorTick { label: "-50", db_val: -50.0, norm_pos: 0.000, is_red: false },
    ScaleMajorTick { label: "40",  db_val: -40.0, norm_pos: 0.100, is_red: false },
    ScaleMajorTick { label: "30",  db_val: -30.0, norm_pos: 0.220, is_red: false },
    ScaleMajorTick { label: "20",  db_val: -20.0, norm_pos: 0.365, is_red: false },
    ScaleMajorTick { label: "10",  db_val: -10.0, norm_pos: 0.545, is_red: false },
    ScaleMajorTick { label: "5",   db_val:  -5.0, norm_pos: 0.665, is_red: false },
    ScaleMajorTick { label: "0",   db_val:   0.0, norm_pos: 0.795, is_red: false },
    ScaleMajorTick { label: "+5",  db_val:   5.0, norm_pos: 1.000, is_red: true  },
];

const DIN_MINOR_TICKS: [ScaleMinorTick; 13] = [
    ScaleMinorTick { norm_pos: 0.0500, is_red: false },
    ScaleMinorTick { norm_pos: 0.1600, is_red: false },
    ScaleMinorTick { norm_pos: 0.2925, is_red: false },
    ScaleMinorTick { norm_pos: 0.4550, is_red: false },
    ScaleMinorTick { norm_pos: 0.6050, is_red: false },
    ScaleMinorTick { norm_pos: 0.6910, is_red: false },
    ScaleMinorTick { norm_pos: 0.7170, is_red: false },
    ScaleMinorTick { norm_pos: 0.7430, is_red: false },
    ScaleMinorTick { norm_pos: 0.7690, is_red: false },
    ScaleMinorTick { norm_pos: 0.8360, is_red: true  },
    ScaleMinorTick { norm_pos: 0.8770, is_red: true  },
    ScaleMinorTick { norm_pos: 0.9180, is_red: true  },
    ScaleMinorTick { norm_pos: 0.9590, is_red: true  },
];

pub fn ScaleRangeFromIni(val: i32) -> ScaleRange {
    match val {
        1 => ScaleRange::ExtendedStudio,
        2 => ScaleRange::DinBroadcast,
        _ => ScaleRange::ClassicVu,
    }
}

pub fn ScaleZeroNorm(scale: ScaleRange) -> f32 {
    match scale {
        ScaleRange::ClassicVu      => ZERO_VU_NORM,
        ScaleRange::ExtendedStudio => EXT_ZERO_NORM,
        ScaleRange::DinBroadcast   => DIN_ZERO_NORM,
    }
}

pub fn ScalePeakMatchedRefLin(scale: ScaleRange) -> f32 {
    match scale {
        ScaleRange::ClassicVu      => CLASSIC_PEAK_REF_LIN,
        ScaleRange::ExtendedStudio => EXTENDED_PEAK_REF_LIN,
        ScaleRange::DinBroadcast   => DIN_PEAK_REF_LIN,
    }
}

pub fn ScaleLabel(scale: ScaleRange) -> &'static str {
    match scale {
        ScaleRange::ClassicVu      => "Classic VU (-20 to +3)",
        ScaleRange::ExtendedStudio => "Extended Studio (-40 to +6)",
        ScaleRange::DinBroadcast   => "Broadcast DIN (-50 to +5)",
    }
}

pub fn ScaleUnitMark(scale: ScaleRange) -> &'static str {
    match scale {
        ScaleRange::ClassicVu      => "VU",
        ScaleRange::ExtendedStudio => "dB",
        ScaleRange::DinBroadcast   => "dB",
    }
}

pub fn ScaleFaceplateSpec(scale: ScaleRange) -> &'static str {
    match scale {
        ScaleRange::ClassicVu      => "0VU = 1.228V",
        ScaleRange::ExtendedStudio => "-40/+6 EXT",
        ScaleRange::DinBroadcast   => "DIN 45406",
    }
}

pub fn ScalePeakMatchedMenuLabel(scale: ScaleRange) -> *const u16 {
    match scale {
        ScaleRange::ClassicVu      => wide_ptr!("Detector: Peak-Matched (0 dBFS = +3 VU)"),
        ScaleRange::ExtendedStudio => wide_ptr!("Detector: Peak-Matched (0 dBFS = +6 dB)"),
        ScaleRange::DinBroadcast   => wide_ptr!("Detector: Peak-Matched (0 dBFS = +5 dB)"),
    }
}

pub fn MajorTickCount(scale: ScaleRange) -> usize {
    match scale {
        ScaleRange::ClassicVu      => MAJOR_TICKS.len(),
        ScaleRange::ExtendedStudio => EXT_MAJOR_TICKS.len(),
        ScaleRange::DinBroadcast   => DIN_MAJOR_TICKS.len(),
    }
}

pub fn GetMajorTick(scale: ScaleRange, idx: usize) -> ScaleMajorTick {
    match scale {
        ScaleRange::ClassicVu => {
            let safe_idx: usize = idx.min(MAJOR_TICKS.len() - 1);
            let t               = &MAJOR_TICKS[safe_idx];
            ScaleMajorTick {
                label:    t.label,
                db_val:   0.0,
                norm_pos: t.norm_pos,
                is_red:   t.is_red,
            }
        }
        ScaleRange::ExtendedStudio => EXT_MAJOR_TICKS[idx.min(EXT_MAJOR_TICKS.len() - 1)],
        ScaleRange::DinBroadcast   => DIN_MAJOR_TICKS[idx.min(DIN_MAJOR_TICKS.len() - 1)],
    }
}

pub fn MinorTickCount(scale: ScaleRange) -> usize {
    match scale {
        ScaleRange::ClassicVu      => MINOR_TICKS.len(),
        ScaleRange::ExtendedStudio => EXT_MINOR_TICKS.len(),
        ScaleRange::DinBroadcast   => DIN_MINOR_TICKS.len(),
    }
}

pub fn GetMinorTick(scale: ScaleRange, idx: usize) -> ScaleMinorTick {
    match scale {
        ScaleRange::ClassicVu => {
            let safe_idx: usize = idx.min(MINOR_TICKS.len() - 1);
            let t               = &MINOR_TICKS[safe_idx];
            ScaleMinorTick {
                norm_pos: t.norm_pos,
                is_red:   t.is_red,
            }
        }
        ScaleRange::ExtendedStudio => EXT_MINOR_TICKS[idx.min(EXT_MINOR_TICKS.len() - 1)],
        ScaleRange::DinBroadcast   => DIN_MINOR_TICKS[idx.min(DIN_MINOR_TICKS.len() - 1)],
    }
}

fn ClassicRatioToNorm(ratio: f32) -> f32 {
    if ratio <= MAJOR_TICKS[0].ratio_lin {
        return 0.0;
    }

    let last_idx: usize = MAJOR_TICKS.len() - 1;
    if ratio >= MAJOR_TICKS[last_idx].ratio_lin {
        return 1.0;
    }

    for idx in 0..last_idx {
        let r0: f32 = MAJOR_TICKS[idx].ratio_lin;
        let r1: f32 = MAJOR_TICKS[idx + 1].ratio_lin;
        if ratio <= r1 {
            let span: f32 = (r1 - r0).max(EPSILON_F32);
            let frac: f32 = ((ratio - r0) / span).clamp(0.0, 1.0);
            let n0:   f32 = MAJOR_TICKS[idx].norm_pos;
            let n1:   f32 = MAJOR_TICKS[idx + 1].norm_pos;
            return n0 + ((n1 - n0) * frac);
        }
    }

    1.0
}

fn TableDbToNorm(ticks: &[ScaleMajorTick], diff_db: f32) -> f32 {
    if diff_db <= ticks[0].db_val {
        return 0.0;
    }

    let last_idx: usize = ticks.len() - 1;
    if diff_db >= ticks[last_idx].db_val {
        return 1.0;
    }

    for idx in 0..last_idx {
        let d0: f32 = ticks[idx].db_val;
        let d1: f32 = ticks[idx + 1].db_val;
        if diff_db <= d1 {
            let span: f32 = (d1 - d0).max(EPSILON_F32);
            let frac: f32 = ((diff_db - d0) / span).clamp(0.0, 1.0);
            let n0:   f32 = ticks[idx].norm_pos;
            let n1:   f32 = ticks[idx + 1].norm_pos;
            return n0 + ((n1 - n0) * frac);
        }
    }

    1.0
}

pub fn SignalToScaleNorm(scale: ScaleRange, sig_lin: f32, ref_lin: f32) -> f32 {
    let ratio: f32 = sig_lin / ref_lin.max(EPSILON_F32);
    match scale {
        ScaleRange::ClassicVu => ClassicRatioToNorm(ratio),
        ScaleRange::ExtendedStudio => {
            if ratio <= LOG_FLOOR_LIN {
                return 0.0;
            }
            TableDbToNorm(&EXT_MAJOR_TICKS, 20.0 * ratio.log10())
        }
        ScaleRange::DinBroadcast => {
            if ratio <= LOG_FLOOR_LIN {
                return 0.0;
            }
            TableDbToNorm(&DIN_MAJOR_TICKS, 20.0 * ratio.log10())
        }
    }
}

pub fn DiffDbToScaleNorm(scale: ScaleRange, diff_db: f32) -> f32 {
    match scale {
        ScaleRange::ClassicVu => {
            if diff_db <= -20.0 {
                return 0.0;
            }
            ClassicRatioToNorm(10.0_f32.powf(diff_db / 20.0))
        }
        ScaleRange::ExtendedStudio => TableDbToNorm(&EXT_MAJOR_TICKS, diff_db),
        ScaleRange::DinBroadcast   => TableDbToNorm(&DIN_MAJOR_TICKS, diff_db),
    }
}