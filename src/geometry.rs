use crate::config::{ARC_HALF_SWEEP_RAD, LayoutMode};
use crate::raster::{SdRoundedBox, SmoothMax};

const PRESET_BAY_HEIGHTS_PX: [u32; 4] = [150, 210, 270, 330];

#[derive(Clone, Copy)]
pub struct BayMetrics {
    pub x0_px:        f32,
    pub y0_px:        f32,
    pub x1_px:        f32,
    pub y1_px:        f32,
    pub cx_px:        f32,
    pub cy_px:        f32,
    pub half_w_px:    f32,
    pub half_h_px:    f32,
    pub bay_h_px:     f32,
    pub corner_r_px:  f32,
    pub shroud_cy_px: f32,
    pub shroud_r_px:  f32,
    pub fillet_k_px:  f32,
    pub pivot_x_px:   f32,
    pub pivot_y_px:   f32,
    pub arc_r_px:     f32,
}

#[derive(Clone, Copy)]
pub struct StereoLayout {
    pub mode:              LayoutMode,
    pub bay_count:         usize,
    pub chassis_margin_px: f32,
    pub left_bay:          BayMetrics,
    pub right_bay:         BayMetrics,
}

fn BuildBayMetrics(x0_px: f32, y0_px: f32, x1_px: f32, y1_px: f32) -> BayMetrics {
    let bay_w_px: f32 = (x1_px - x0_px).max(1.0);
    let bay_h_px: f32 = (y1_px - y0_px).max(1.0);
    let cx_px:    f32 = 0.5 * (x0_px + x1_px);
    let cy_px:    f32 = 0.5 * (y0_px + y1_px);

    BayMetrics {
        x0_px,
        y0_px,
        x1_px,
        y1_px,
        cx_px,
        cy_px,
        half_w_px:    0.5 * bay_w_px,
        half_h_px:    0.5 * bay_h_px,
        bay_h_px,
        corner_r_px:  bay_h_px * 0.115,
        shroud_cy_px: y1_px + (bay_h_px * 0.035),
        shroud_r_px:  bay_h_px * 0.220,
        fillet_k_px:  bay_h_px * 0.045,
        pivot_x_px:   cx_px,
        pivot_y_px:   y1_px + (bay_h_px * 0.080),
        arc_r_px:     bay_h_px * 0.680,
    }
}

pub fn LayoutAspectRatio(mode: LayoutMode) -> (i32, i32) {
    match mode {
        LayoutMode::HorizontalStereo => (8, 3),
        LayoutMode::VerticalStack    => (2, 3),
        LayoutMode::SingleMono       => (4, 3),
        LayoutMode::SingleDualNeedle => (4, 3),
    }
}

pub fn LayoutMinMaxClient(mode: LayoutMode) -> (u32, u32, u32, u32) {
    match mode {
        LayoutMode::HorizontalStereo => (320, 120, 1200, 450),
        LayoutMode::VerticalStack    => (180, 270, 600,  900),
        LayoutMode::SingleMono       => (180, 135, 640,  480),
        LayoutMode::SingleDualNeedle => (180, 135, 640,  480),
    }
}

pub fn LayoutPresetSize(mode: LayoutMode, preset_idx: usize) -> (u32, u32) {
    let idx:    usize = preset_idx.min(PRESET_BAY_HEIGHTS_PX.len() - 1);
    let base_h: u32   = PRESET_BAY_HEIGHTS_PX[idx];

    match mode {
        LayoutMode::HorizontalStereo => ((base_h * 8) / 3, base_h),
        LayoutMode::VerticalStack    => ((base_h * 4) / 3, base_h * 2),
        LayoutMode::SingleMono       => ((base_h * 4) / 3, base_h),
        LayoutMode::SingleDualNeedle => ((base_h * 4) / 3, base_h),
    }
}

pub fn MatchLayoutSizePreset(mode: LayoutMode, width_px: u32, height_px: u32) -> Option<usize> {
    for idx in 0..PRESET_BAY_HEIGHTS_PX.len() {
        let (pw, ph): (u32, u32) = LayoutPresetSize(mode, idx);
        if pw == width_px && ph == height_px {
            return Some(idx);
        }
    }
    None
}

pub fn ComputeLayout(width_px: u32, height_px: u32, mode: LayoutMode) -> StereoLayout {
    let w_f32: f32 = (width_px.max(1)) as f32;
    let h_f32: f32 = (height_px.max(1)) as f32;

    match mode {
        LayoutMode::HorizontalStereo => {
            let margin_px:  f32        = (h_f32 * 0.062).max(6.0);
            let mid_gap_px: f32        = (h_f32 * 0.095).max(8.0);
            let half_w_px:  f32        = 0.5 * w_f32;
            let left_bay:   BayMetrics = BuildBayMetrics(
                margin_px,
                margin_px,
                (half_w_px - (0.5 * mid_gap_px)).max(margin_px + 2.0),
                (h_f32 - margin_px).max(margin_px + 2.0),
            );
            let right_bay: BayMetrics = BuildBayMetrics(
                (half_w_px + (0.5 * mid_gap_px)).min(w_f32 - margin_px - 2.0),
                margin_px,
                (w_f32 - margin_px).max(half_w_px + 2.0),
                (h_f32 - margin_px).max(margin_px + 2.0),
            );
            StereoLayout { mode, bay_count: 2, chassis_margin_px: margin_px, left_bay, right_bay }
        }
        LayoutMode::VerticalStack => {
            let half_h_px:  f32        = 0.5 * h_f32;
            let margin_px:  f32        = (half_h_px * 0.062).max(6.0);
            let mid_gap_px: f32        = (half_h_px * 0.095).max(8.0);
            let top_bay:    BayMetrics = BuildBayMetrics(
                margin_px,
                margin_px,
                (w_f32 - margin_px).max(margin_px + 2.0),
                (half_h_px - (0.5 * mid_gap_px)).max(margin_px + 2.0),
            );
            let bot_bay: BayMetrics = BuildBayMetrics(
                margin_px,
                (half_h_px + (0.5 * mid_gap_px)).min(h_f32 - margin_px - 2.0),
                (w_f32 - margin_px).max(margin_px + 2.0),
                (h_f32 - margin_px).max(half_h_px + 2.0),
            );
            StereoLayout { mode, bay_count: 2, chassis_margin_px: margin_px, left_bay: top_bay, right_bay: bot_bay }
        }
        LayoutMode::SingleMono | LayoutMode::SingleDualNeedle => {
            let margin_px: f32        = (h_f32 * 0.062).max(6.0);
            let single:    BayMetrics = BuildBayMetrics(
                margin_px,
                margin_px,
                (w_f32 - margin_px).max(margin_px + 2.0),
                (h_f32 - margin_px).max(margin_px + 2.0),
            );
            StereoLayout { mode, bay_count: 1, chassis_margin_px: margin_px, left_bay: single, right_bay: single }
        }
    }
}

#[allow(dead_code)]
pub fn ComputeStereoLayout(width_px: u32, height_px: u32) -> StereoLayout {
    ComputeLayout(width_px, height_px, LayoutMode::HorizontalStereo)
}

pub fn EvalApertureSdf(bay: &BayMetrics, x_px: f32, y_px: f32) -> f32 {
    let sd_box_px:   f32 = SdRoundedBox(
        x_px - bay.cx_px,
        y_px - bay.cy_px,
        bay.half_w_px,
        bay.half_h_px,
        bay.corner_r_px,
    );
    let dx_px:       f32 = x_px - bay.cx_px;
    let dy_px:       f32 = y_px - bay.shroud_cy_px;
    let sd_notch_px: f32 = ((dx_px * dx_px) + (dy_px * dy_px)).sqrt() - bay.shroud_r_px;

    SmoothMax(sd_box_px, -sd_notch_px, bay.fillet_k_px)
}

pub fn NormToAngleRad(vu_norm: f32) -> f32 {
    let clamped_norm: f32 = vu_norm.clamp(0.0, 1.0);
    -ARC_HALF_SWEEP_RAD + (2.0 * ARC_HALF_SWEEP_RAD * clamped_norm)
}

pub fn PolarToPoint(bay: &BayMetrics, angle_rad: f32, radius_px: f32) -> (f32, f32) {
    let x_px: f32 = bay.pivot_x_px + (radius_px * angle_rad.sin());
    let y_px: f32 = bay.pivot_y_px - (radius_px * angle_rad.cos());
    (x_px, y_px)
}