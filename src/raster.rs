use crate::config::EPSILON_F32;
use crate::geometry::BayMetrics;

pub fn BlendPixel(dst_rgb: u32, src_rgb: u32, raw_alpha: f32) -> u32 {
    let alpha: f32 = raw_alpha.clamp(0.0, 1.0);
    if alpha < EPSILON_F32 {
        return dst_rgb;
    }

    let inv_alpha: f32 = 1.0 - alpha;

    let dst_r: f32 = ((dst_rgb >> 16) & 0xFF) as f32;
    let dst_g: f32 = ((dst_rgb >> 8) & 0xFF) as f32;
    let dst_b: f32 = (dst_rgb & 0xFF) as f32;

    let src_r: f32 = ((src_rgb >> 16) & 0xFF) as f32;
    let src_g: f32 = ((src_rgb >> 8) & 0xFF) as f32;
    let src_b: f32 = (src_rgb & 0xFF) as f32;

    let out_r: u32 = ((dst_r * inv_alpha) + (src_r * alpha) + 0.5) as u32;
    let out_g: u32 = ((dst_g * inv_alpha) + (src_g * alpha) + 0.5) as u32;
    let out_b: u32 = ((dst_b * inv_alpha) + (src_b * alpha) + 0.5) as u32;

    (out_r.min(255) << 16) | (out_g.min(255) << 8) | out_b.min(255)
}

pub fn SdRoundedBox(px_px: f32, py_px: f32, bx_px: f32, by_px: f32, r_px: f32) -> f32 {
    let qx_px:   f32 = px_px.abs() - bx_px + r_px;
    let qy_px:   f32 = py_px.abs() - by_px + r_px;
    let out_x:   f32 = qx_px.max(0.0);
    let out_y:   f32 = qy_px.max(0.0);
    let outside: f32 = ((out_x * out_x) + (out_y * out_y)).sqrt();
    let inside:  f32 = qx_px.max(qy_px).min(0.0);

    outside + inside - r_px
}

pub fn SmoothMax(a: f32, b: f32, k: f32) -> f32 {
    if k < EPSILON_F32 {
        return a.max(b);
    }

    let h: f32 = (k - (a - b).abs()).max(0.0) / k;
    a.max(b) + (0.25 * h * h * k)
}

pub fn SdTaperedSegment(
    px_px: f32,
    py_px: f32,
    ax_px: f32,
    ay_px: f32,
    bx_px: f32,
    by_px: f32,
    ra_px: f32,
    rb_px: f32,
) -> f32 {
    let pax_px: f32 = px_px - ax_px;
    let pay_px: f32 = py_px - ay_px;
    let bax_px: f32 = bx_px - ax_px;
    let bay_px: f32 = by_px - ay_px;
    let denom:  f32 = (bax_px * bax_px) + (bay_px * bay_px);

    let h: f32 = if denom > EPSILON_F32 {
        (((pax_px * bax_px) + (pay_px * bay_px)) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let dx_px:   f32 = pax_px - (bax_px * h);
    let dy_px:   f32 = pay_px - (bay_px * h);
    let r_local: f32 = ra_px + ((rb_px - ra_px) * h);

    ((dx_px * dx_px) + (dy_px * dy_px)).sqrt() - r_local
}

pub fn SdOrientedEllipse(
    px_px:      f32,
    py_px:      f32,
    cx_px:      f32,
    cy_px:      f32,
    axis_x:     f32,
    axis_y:     f32,
    semi_a_px:  f32,
    semi_b_px:  f32,
) -> f32 {
    let dx_px:  f32 = px_px - cx_px;
    let dy_px:  f32 = py_px - cy_px;
    let u_px:   f32 = (dx_px * axis_x) + (dy_px * axis_y);
    let v_px:   f32 = (-dx_px * axis_y) + (dy_px * axis_x);
    let inv_a:  f32 = 1.0 / semi_a_px.max(EPSILON_F32);
    let inv_b:  f32 = 1.0 / semi_b_px.max(EPSILON_F32);
    let nu:     f32 = u_px * inv_a;
    let nv:     f32 = v_px * inv_b;
    let k0:     f32 = ((nu * nu) + (nv * nv)).sqrt();
    let k1:     f32 = ((nu * inv_a) * (nu * inv_a) + (nv * inv_b) * (nv * inv_b)).sqrt();

    if k1 > EPSILON_F32 {
        (k0 * (k0 - 1.0)) / k1
    } else {
        -semi_b_px
    }
}

pub fn DrawAaSegment(
    pixels:    &mut [u32],
    width_px:  usize,
    height_px: usize,
    ax_px:     f32,
    ay_px:     f32,
    bx_px:     f32,
    by_px:     f32,
    half_w_px: f32,
    color_rgb: u32,
) {
    let pad_px: f32   = half_w_px + 1.5;
    let min_x:  usize = (ax_px.min(bx_px) - pad_px).floor().max(0.0) as usize;
    let max_x:  usize = ((ax_px.max(bx_px) + pad_px).ceil().max(0.0) as usize).min(width_px.saturating_sub(1));
    let min_y:  usize = (ay_px.min(by_px) - pad_px).floor().max(0.0) as usize;
    let max_y:  usize = ((ay_px.max(by_px) + pad_px).ceil().max(0.0) as usize).min(height_px.saturating_sub(1));

    for y_px in min_y..=max_y {
        let row_offset: usize = y_px * width_px;
        let fy_px:      f32   = (y_px as f32) + 0.5;

        for x_px in min_x..=max_x {
            let fx_px: f32 = (x_px as f32) + 0.5;
            let sd_px: f32 = SdTaperedSegment(fx_px, fy_px, ax_px, ay_px, bx_px, by_px, half_w_px, half_w_px);
            let alpha: f32 = (0.5 - sd_px).clamp(0.0, 1.0);

            if alpha > EPSILON_F32 {
                let idx: usize = row_offset + x_px;
                pixels[idx] = BlendPixel(pixels[idx], color_rgb, alpha);
            }
        }
    }
}

pub fn DrawAaArc(
    pixels:    &mut [u32],
    width_px:  usize,
    height_px: usize,
    bay:       &BayMetrics,
    start_rad: f32,
    end_rad:   f32,
    radius_px: f32,
    half_w_px: f32,
    color_rgb: u32,
) {
    let min_x: usize = bay.x0_px.floor().max(0.0) as usize;
    let max_x: usize = (bay.x1_px.ceil().max(0.0) as usize).min(width_px.saturating_sub(1));
    let min_y: usize = bay.y0_px.floor().max(0.0) as usize;
    let max_y: usize = (bay.y1_px.ceil().max(0.0) as usize).min(height_px.saturating_sub(1));

    for y_px in min_y..=max_y {
        let row_offset: usize = y_px * width_px;
        let dy_px:      f32   = ((y_px as f32) + 0.5) - bay.pivot_y_px;

        for x_px in min_x..=max_x {
            let dx_px:    f32 = ((x_px as f32) + 0.5) - bay.pivot_x_px;
            let dist_px:  f32 = ((dx_px * dx_px) + (dy_px * dy_px)).sqrt();
            let rad_d_px: f32 = (dist_px - radius_px).abs() - half_w_px;

            if rad_d_px > 1.0 {
                continue;
            }

            let theta_rad:  f32 = dx_px.atan2(-dy_px);
            let clamped:    f32 = theta_rad.clamp(start_rad, end_rad);
            let ang_err_px: f32 = (theta_rad - clamped).abs() * radius_px;
            let cov_r:      f32 = (0.5 - rad_d_px).clamp(0.0, 1.0);
            let cov_a:      f32 = (0.5 - ang_err_px).clamp(0.0, 1.0);
            let alpha:      f32 = cov_r * cov_a;

            if alpha > EPSILON_F32 {
                let idx: usize = row_offset + x_px;
                pixels[idx] = BlendPixel(pixels[idx], color_rgb, alpha);
            }
        }
    }
}