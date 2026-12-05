use crate::config::{DialPalette, EPSILON_F32};
use crate::framebuffer::DirtyRect;
use crate::geometry::{BayMetrics, EvalApertureSdf, NormToAngleRad, PolarToPoint};
use crate::raster::{BlendPixel, SdOrientedEllipse, SdTaperedSegment};

struct NeedlePose {
    ax_px:      f32,
    ay_px:      f32,
    bx_px:      f32,
    by_px:      f32,
    boss_x_px:  f32,
    boss_y_px:  f32,
    axis_x:     f32,
    axis_y:     f32,
    base_r_px:  f32,
    tip_r_px:   f32,
    semi_a_px:  f32,
    semi_b_px:  f32,
    shad_dx_px: f32,
    shad_dy_px: f32,
    shad_blur:  f32,
}

fn BuildNeedlePose(bay: &BayMetrics, vu_norm: f32) -> NeedlePose {
    let angle_rad:        f32        = NormToAngleRad(vu_norm);
    let start_r_px:       f32        = bay.shroud_r_px * 0.55;
    let tip_len_px:       f32        = bay.arc_r_px + (bay.bay_h_px * 0.052);
    let boss_r_px:        f32        = bay.bay_h_px * 0.505;
    let (ax, ay):         (f32, f32) = PolarToPoint(bay, angle_rad, start_r_px);
    let (bx, by):         (f32, f32) = PolarToPoint(bay, angle_rad, tip_len_px);
    let (boss_x, boss_y): (f32, f32) = PolarToPoint(bay, angle_rad, boss_r_px);

    NeedlePose {
        ax_px:      ax,
        ay_px:      ay,
        bx_px:      bx,
        by_px:      by,
        boss_x_px:  boss_x,
        boss_y_px:  boss_y,
        axis_x:     angle_rad.sin(),
        axis_y:     -angle_rad.cos(),
        base_r_px:  (bay.bay_h_px * 0.0072).max(0.85),
        tip_r_px:   (bay.bay_h_px * 0.0028).max(0.40),
        semi_a_px:  (bay.bay_h_px * 0.0320).max(2.90),
        semi_b_px:  (bay.bay_h_px * 0.0155).max(1.65),
        shad_dx_px: (bay.bay_h_px * 0.0140).max(1.80),
        shad_dy_px: (bay.bay_h_px * 0.0180).max(2.20),
        shad_blur:  (bay.bay_h_px * 0.0150).max(1.80),
    }
}

fn EvalNeedleSdf(pose: &NeedlePose, x_px: f32, y_px: f32) -> f32 {
    let sd_shaft_px: f32 = SdTaperedSegment(
        x_px,
        y_px,
        pose.ax_px,
        pose.ay_px,
        pose.bx_px,
        pose.by_px,
        pose.base_r_px,
        pose.tip_r_px,
    );
    let sd_boss_px: f32 = SdOrientedEllipse(
        x_px,
        y_px,
        pose.boss_x_px,
        pose.boss_y_px,
        pose.axis_x,
        pose.axis_y,
        pose.semi_a_px,
        pose.semi_b_px,
    );

    sd_shaft_px.min(sd_boss_px)
}

pub fn RenderNeedle(
    pixels:    &mut [u32],
    width_px:  usize,
    height_px: usize,
    bay:       &BayMetrics,
    pal:       &DialPalette,
    vu_norm:   f32,
) -> DirtyRect {
    let pose:   NeedlePose = BuildNeedlePose(bay, vu_norm);
    let pad_px: f32        = pose.semi_a_px + pose.shad_dy_px + pose.shad_blur + 3.0;

    let raw_min_x: f32 = pose.ax_px.min(pose.bx_px) - pad_px;
    let raw_max_x: f32 = pose.ax_px.max(pose.bx_px) + pad_px;
    let raw_min_y: f32 = pose.ay_px.min(pose.by_px) - pad_px;
    let raw_max_y: f32 = pose.ay_px.max(pose.by_px) + pad_px;

    let min_x: usize = raw_min_x.max(bay.x0_px).floor().max(0.0) as usize;
    let max_x: usize = (raw_max_x.min(bay.x1_px).ceil().max(0.0) as usize).min(width_px.saturating_sub(1));
    let min_y: usize = raw_min_y.max(bay.y0_px).floor().max(0.0) as usize;
    let max_y: usize = (raw_max_y.min(bay.y1_px).ceil().max(0.0) as usize).min(height_px.saturating_sub(1));

    if min_x > max_x || min_y > max_y {
        return DirtyRect::Empty();
    }

    for y_px in min_y..=max_y {
        let row_offset: usize = y_px * width_px;
        let fy_px:      f32   = (y_px as f32) + 0.5;

        for x_px in min_x..=max_x {
            let fx_px:      f32 = (x_px as f32) + 0.5;
            let clip_sd_px: f32 = EvalApertureSdf(bay, fx_px, fy_px);
            let clip_alpha: f32 = (-clip_sd_px - 0.5).clamp(0.0, 1.0);

            if clip_alpha < EPSILON_F32 {
                continue;
            }

            let idx:       usize = row_offset + x_px;
            let mut color: u32   = pixels[idx];

            let sd_shad_px: f32 = EvalNeedleSdf(&pose, fx_px - pose.shad_dx_px, fy_px - pose.shad_dy_px);
            if sd_shad_px < pose.shad_blur {
                let shad_cov: f32 = (1.0 - ((sd_shad_px + 0.4) / pose.shad_blur).clamp(0.0, 1.0))
                    * pal.shadow_opacity
                    * clip_alpha;
                color = BlendPixel(color, pal.shadow_rgb, shad_cov);
            }

            let sd_needle_px: f32 = EvalNeedleSdf(&pose, fx_px, fy_px);
            let needle_alpha: f32 = (0.5 - sd_needle_px).clamp(0.0, 1.0) * clip_alpha;
            if needle_alpha > EPSILON_F32 {
                color = BlendPixel(color, pal.needle_rgb, needle_alpha);
            }

            pixels[idx] = color;
        }
    }

    DirtyRect {
        min_x,
        min_y,
        max_x,
        max_y,
        valid: true,
    }
}

pub fn RenderGhostNeedle(
    pixels:    &mut [u32],
    width_px:  usize,
    height_px: usize,
    bay:       &BayMetrics,
    pal:       &DialPalette,
    vu_norm:   f32,
) -> DirtyRect {
    if vu_norm <= 0.001 {
        return DirtyRect::Empty();
    }

    let angle_rad: f32        = NormToAngleRad(vu_norm);
    let start_r:   f32        = bay.shroud_r_px * 0.65;
    let tip_r:     f32        = bay.arc_r_px + (bay.bay_h_px * 0.048);
    let (ax, ay):  (f32, f32) = PolarToPoint(bay, angle_rad, start_r);
    let (bx, by):  (f32, f32) = PolarToPoint(bay, angle_rad, tip_r);
    let base_r:    f32        = (bay.bay_h_px * 0.0046).max(0.65);
    let tip_w:     f32        = (bay.bay_h_px * 0.0022).max(0.35);
    let pad_px:    f32        = base_r + 2.5;

    let min_x: usize = (ax.min(bx) - pad_px).max(bay.x0_px).floor().max(0.0) as usize;
    let max_x: usize = ((ax.max(bx) + pad_px).min(bay.x1_px).ceil().max(0.0) as usize).min(width_px.saturating_sub(1));
    let min_y: usize = (ay.min(by) - pad_px).max(bay.y0_px).floor().max(0.0) as usize;
    let max_y: usize = ((ay.max(by) + pad_px).min(bay.y1_px).ceil().max(0.0) as usize).min(height_px.saturating_sub(1));

    if min_x > max_x || min_y > max_y {
        return DirtyRect::Empty();
    }

    for y_px in min_y..=max_y {
        let row_offset: usize = y_px * width_px;
        let fy_px:      f32   = (y_px as f32) + 0.5;

        for x_px in min_x..=max_x {
            let fx_px:      f32 = (x_px as f32) + 0.5;
            let clip_sd_px: f32 = EvalApertureSdf(bay, fx_px, fy_px);
            let clip_alpha: f32 = (-clip_sd_px - 0.5).clamp(0.0, 1.0);

            if clip_alpha < EPSILON_F32 {
                continue;
            }

            let sd_px: f32 = SdTaperedSegment(fx_px, fy_px, ax, ay, bx, by, base_r, tip_w);
            let cov:   f32 = (0.5 - sd_px).clamp(0.0, 1.0) * 0.44 * clip_alpha;
            if cov > EPSILON_F32 {
                let idx: usize = row_offset + x_px;
                pixels[idx] = BlendPixel(pixels[idx], pal.red_rgb, cov);
            }
        }
    }

    DirtyRect { min_x, min_y, max_x, max_y, valid: true }
}

pub fn RenderSecondaryNeedle(
    pixels:    &mut [u32],
    width_px:  usize,
    height_px: usize,
    bay:       &BayMetrics,
    pal:       &DialPalette,
    vu_norm:   f32,
) -> DirtyRect {
    let angle_rad: f32        = NormToAngleRad(vu_norm);
    let start_r:   f32        = bay.shroud_r_px * 0.65;
    let tip_r:     f32        = bay.arc_r_px + (bay.bay_h_px * 0.052);
    let (ax, ay):  (f32, f32) = PolarToPoint(bay, angle_rad, start_r);
    let (bx, by):  (f32, f32) = PolarToPoint(bay, angle_rad, tip_r);
    let base_r:    f32        = (bay.bay_h_px * 0.0068).max(0.95);
    let tip_w:     f32        = (bay.bay_h_px * 0.0028).max(0.45);
    let sh_dx_px:  f32        = (bay.bay_h_px * 0.011).max(1.2);
    let sh_dy_px:  f32        = (bay.bay_h_px * 0.014).max(1.5);
    let pad_px:    f32        = base_r + sh_dx_px.max(sh_dy_px) + 2.5;

    let min_x: usize = (ax.min(bx) - pad_px).max(bay.x0_px).floor().max(0.0) as usize;
    let max_x: usize = ((ax.max(bx) + pad_px).min(bay.x1_px).ceil().max(0.0) as usize).min(width_px.saturating_sub(1));
    let min_y: usize = (ay.min(by) - pad_px).max(bay.y0_px).floor().max(0.0) as usize;
    let max_y: usize = ((ay.max(by) + pad_px).min(bay.y1_px).ceil().max(0.0) as usize).min(height_px.saturating_sub(1));

    if min_x > max_x || min_y > max_y {
        return DirtyRect::Empty();
    }

    for y_px in min_y..=max_y {
        let row_offset: usize = y_px * width_px;
        let fy_px:      f32   = (y_px as f32) + 0.5;

        for x_px in min_x..=max_x {
            let fx_px:      f32 = (x_px as f32) + 0.5;
            let clip_sd_px: f32 = EvalApertureSdf(bay, fx_px, fy_px);
            let clip_alpha: f32 = (-clip_sd_px - 0.5).clamp(0.0, 1.0);

            if clip_alpha < EPSILON_F32 {
                continue;
            }

            let     idx:   usize = row_offset + x_px;
            let mut color: u32   = pixels[idx];

            let sh_sd_px: f32 = SdTaperedSegment(
                fx_px - sh_dx_px,
                fy_px - sh_dy_px,
                ax,
                ay,
                bx,
                by,
                base_r * 1.15,
                tip_w * 1.15,
            );
            let sh_cov: f32 = (0.7 - sh_sd_px).clamp(0.0, 1.0) * 0.24 * clip_alpha;
            if sh_cov > EPSILON_F32 {
                color = BlendPixel(color, pal.shadow_rgb, sh_cov);
            }

            let sd_px: f32 = SdTaperedSegment(fx_px, fy_px, ax, ay, bx, by, base_r, tip_w);
            let cov:   f32 = (0.5 - sd_px).clamp(0.0, 1.0) * 0.94 * clip_alpha;
            if cov > EPSILON_F32 {
                color = BlendPixel(color, pal.red_rgb, cov);
            }

            pixels[idx] = color;
        }
    }

    DirtyRect { min_x, min_y, max_x, max_y, valid: true }
}