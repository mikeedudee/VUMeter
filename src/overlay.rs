use core::fmt::write;

use windows_sys::Win32::Foundation::BOOL;
use windows_sys::Win32::Graphics::Gdi::{
    HDC, HFONT, HGDIOBJ, SelectObject, SetBkMode, SetTextAlign, SetTextColor, TA_LEFT, TA_TOP,
    TRANSPARENT, TextOutW,
};

use crate::ballistics::ClipLedState;
use crate::config::{DialPalette, EPSILON_F32, StackWideWriter};
use crate::framebuffer::DirtyRect;
use crate::geometry::BayMetrics;
use crate::raster::{BlendPixel, SdRoundedBox};

const LED_BEZEL_RGB:       u32 = 0x004E5258;
const LED_OFF_LENS_RGB:    u32 = 0x0026282C;
const LED_SPECULAR_RGB:    u32 = 0x00FFF6EE;
const LED_WARN_BODY_RGB:   u32 = 0x00B81D18;
const LED_WARN_CORE_RGB:   u32 = 0x00E85850;
const LED_WARN_HALO_RGB:   u32 = 0x009E1410;
const LED_CLIP_BODY_RGB:   u32 = 0x00FF201A;
const LED_CLIP_CORE_RGB:   u32 = 0x00FFD4CE;
const LED_CLIP_HALO_RGB:   u32 = 0x00EB1612;

const PHASE_TRACK_BG_RGB:  u32 = 0x0015171C;
const PHASE_TRACK_RIM_RGB: u32 = 0x00383D46;
const PHASE_ZERO_TICK_RGB: u32 = 0x008A929E;
const PHASE_POS_FILL_RGB:  u32 = 0x002FC476;
const PHASE_NEG_FILL_RGB:  u32 = 0x00E0382E;
const PHASE_PIP_RGB:       u32 = 0x00F2F6FA;

const FLOOR_TDB:           i32 = -990;

fn RgbToColorRefBgr(rgb: u32) -> u32 {
    ((rgb & 0xFF) << 16) | (rgb & 0x0000_FF00) | ((rgb >> 16) & 0xFF)
}

fn WideStrLen(buf: &[u16]) -> usize {
    let mut len: usize = 0;
    while len < buf.len() && buf[len] != 0 {
        len += 1;
    }
    len
}

fn FormatTenthsDb(buf: &mut [u16; 20], tenths_db: i32, unit: &str) -> usize {
    let mut writer: StackWideWriter = StackWideWriter::New(buf);
    if tenths_db <= FLOOR_TDB {
        let _ = write(&mut writer, format_args!("-inf {}", unit));
    } else {
        let sign:  char = if tenths_db < 0 { '-' } else { '+' };
        let abs_t: i32  = tenths_db.abs();
        let whole: i32  = abs_t / 10;
        let frac:  i32  = abs_t % 10;
        let _           = write(&mut writer, format_args!("{}{}.{} {}", sign, whole, frac, unit));
    }
    WideStrLen(buf)
}

fn FormatPeakTenthsDb(buf: &mut [u16; 20], peak_tdb: i32) -> usize {
    let mut writer: StackWideWriter = StackWideWriter::New(buf);
    if peak_tdb <= FLOOR_TDB {
        let _ = write(&mut writer, format_args!("PK ---"));
    } else {
        let sign:  char = if peak_tdb < 0 { '-' } else { '+' };
        let abs_t: i32  = peak_tdb.abs();
        let whole: i32  = abs_t / 10;
        let frac:  i32  = abs_t % 10;
        let _           = write(&mut writer, format_args!("PK {}{}.{}", sign, whole, frac));
    }
    WideStrLen(buf)
}

pub fn RenderNumericReadout(
    hdc:       HDC,
    font:      HFONT,
    width_px:  usize,
    height_px: usize,
    bay:       &BayMetrics,
    pal:       &DialPalette,
    live_tdb:  i32,
    peak_tdb:  i32,
    is_lufs:   bool,
) -> DirtyRect {
    if hdc.is_null() || font.is_null() {
        return DirtyRect::Empty();
    }

    let font_h_px: f32   = (bay.bay_h_px * 0.068).clamp(9.0, 18.0);
    let x0_px:     f32   = bay.x0_px + (bay.bay_h_px * 0.082);
    let y0_px:     f32   = bay.y0_px + (bay.bay_h_px * 0.056);
    let line_step: i32   = (font_h_px * 1.05).ceil() as i32;
    let box_w_px:  f32   = font_h_px * 6.4;
    let box_h_px:  f32   = (line_step as f32) * 2.15;

    let min_x: usize = x0_px.floor().max(0.0) as usize;
    let max_x: usize = ((x0_px + box_w_px).min(bay.x1_px).ceil().max(0.0) as usize).min(width_px.saturating_sub(1));
    let min_y: usize = y0_px.floor().max(0.0) as usize;
    let max_y: usize = ((y0_px + box_h_px).min(bay.y1_px).ceil().max(0.0) as usize).min(height_px.saturating_sub(1));

    if min_x > max_x || min_y > max_y {
        return DirtyRect::Empty();
    }

    let mut line1_buf: [u16; 20] = [0u16; 20];
    let mut line2_buf: [u16; 20] = [0u16; 20];
    let     unit:      &str      = if is_lufs { "LU" } else { "dB" };
    let     len1:      usize     = FormatTenthsDb(&mut line1_buf, live_tdb, unit);
    let     len2:      usize     = FormatPeakTenthsDb(&mut line2_buf, peak_tdb);
    let     pk_bgr:    u32       = if peak_tdb >= -10 { RgbToColorRefBgr(pal.red_rgb) } else { pal.text_muted_bgr };

    unsafe {
        let old_font: HGDIOBJ = SelectObject(hdc, font as HGDIOBJ);
        let _old_bk:  i32     = SetBkMode(hdc, TRANSPARENT as i32);
        let _old_aln: u32     = SetTextAlign(hdc, (TA_LEFT as u32) | (TA_TOP as u32));

        let _c1: u32  = SetTextColor(hdc, pal.text_ink_bgr);
        let _t1: BOOL = TextOutW(hdc, min_x as i32, min_y as i32, line1_buf.as_ptr(), len1 as i32);

        let _c2: u32  = SetTextColor(hdc, pk_bgr);
        let _t2: BOOL = TextOutW(hdc, min_x as i32, (min_y as i32) + line_step, line2_buf.as_ptr(), len2 as i32);

        let _rest: HGDIOBJ = SelectObject(hdc, old_font);
    }

    DirtyRect { min_x, min_y, max_x, max_y, valid: true }
}

pub fn RenderClipLed(
    pixels:    &mut [u32],
    width_px:  usize,
    height_px: usize,
    bay:       &BayMetrics,
    led_state: ClipLedState,
) -> DirtyRect {
    let cx_px:    f32 = bay.x1_px - (bay.bay_h_px * 0.115);
    let cy_px:    f32 = bay.y0_px + (bay.bay_h_px * 0.115);
    let r_bezel:  f32 = (bay.bay_h_px * 0.034).max(3.6);
    let r_lens:   f32 = r_bezel * 0.72;
    let r_halo:   f32 = r_bezel * 2.15;
    let pad_px:   f32 = r_halo + 1.5;

    let min_x: usize = (cx_px - pad_px).max(bay.x0_px).floor().max(0.0) as usize;
    let max_x: usize = ((cx_px + pad_px).min(bay.x1_px).ceil().max(0.0) as usize).min(width_px.saturating_sub(1));
    let min_y: usize = (cy_px - pad_px).max(bay.y0_px).floor().max(0.0) as usize;
    let max_y: usize = ((cy_px + pad_px).min(bay.y1_px).ceil().max(0.0) as usize).min(height_px.saturating_sub(1));

    if min_x > max_x || min_y > max_y {
        return DirtyRect::Empty();
    }

    let (body_rgb, core_rgb, halo_rgb, halo_gain): (u32, u32, u32, f32) = match led_state {
        ClipLedState::Off         => (LED_OFF_LENS_RGB,  LED_SPECULAR_RGB,  0,                 0.00),
        ClipLedState::WarnAmber   => (LED_WARN_BODY_RGB, LED_WARN_CORE_RGB, LED_WARN_HALO_RGB, 0.26),
        ClipLedState::ClipLatched => (LED_CLIP_BODY_RGB, LED_CLIP_CORE_RGB, LED_CLIP_HALO_RGB, 0.62),
    };

    for y_px in min_y..=max_y {
        let row_offset: usize = y_px * width_px;
        let dy_px:      f32   = ((y_px as f32) + 0.5) - cy_px;

        for x_px in min_x..=max_x {
            let dx_px:   f32 = ((x_px as f32) + 0.5) - cx_px;
            let dist_px: f32 = ((dx_px * dx_px) + (dy_px * dy_px)).sqrt();

            if dist_px > r_halo + 1.0 {
                continue;
            }

            let     idx:   usize = row_offset + x_px;
            let mut color: u32   = pixels[idx];

            if halo_gain > EPSILON_F32 && dist_px < r_halo {
                let falloff: f32 = (1.0 - (dist_px / r_halo)).clamp(0.0, 1.0);
                color = BlendPixel(color, halo_rgb, falloff * falloff * halo_gain);
            }

            let bezel_cov: f32 = (0.5 - (dist_px - r_bezel)).clamp(0.0, 1.0);
            if bezel_cov > EPSILON_F32 {
                color = BlendPixel(color, LED_BEZEL_RGB, bezel_cov);
            }

            let lens_cov: f32 = (0.5 - (dist_px - r_lens)).clamp(0.0, 1.0);
            if lens_cov > EPSILON_F32 {
                let s_dx:      f32 = dx_px + (r_lens * 0.28);
                let s_dy:      f32 = dy_px + (r_lens * 0.28);
                let spec_dist: f32 = ((s_dx * s_dx) + (s_dy * s_dy)).sqrt();
                let spec_t:    f32 = (1.0 - (spec_dist / (r_lens * 0.85))).clamp(0.0, 1.0);
                let spec_amt:  f32 = if led_state == ClipLedState::Off { spec_t * spec_t * 0.28 } else { spec_t * 0.72 };
                let lens_rgb:  u32 = BlendPixel(body_rgb, core_rgb, spec_amt);
                color = BlendPixel(color, lens_rgb, lens_cov);
            }

            pixels[idx] = color;
        }
    }

    DirtyRect { min_x, min_y, max_x, max_y, valid: true }
}

pub fn RenderPhaseStrip(
    pixels:            &mut [u32],
    width_px:          usize,
    height_px:         usize,
    _pal:              &DialPalette,
    chassis_margin_px: f32,
    phase_corr:        f32,
) -> DirtyRect {
    let w_f32:      f32 = width_px as f32;
    let h_f32:      f32 = height_px as f32;
    let margin_px:  f32 = chassis_margin_px.max(6.0);
    let bar_half_w: f32 = (w_f32 * 0.24).max(36.0).min((w_f32 * 0.42).max(36.0));
    let bar_half_h: f32 = (margin_px * 0.23).clamp(1.6, 3.0);
    let cx_px:      f32 = 0.5 * w_f32;
    let cy_px:      f32 = h_f32 - (margin_px * 0.48);
    let corr_clamp: f32 = phase_corr.clamp(-1.0, 1.0);
    let pip_x_px:   f32 = cx_px + (corr_clamp * (bar_half_w - 1.5));
    let fill_rgb:   u32 = if corr_clamp >= 0.0 { PHASE_POS_FILL_RGB } else { PHASE_NEG_FILL_RGB };
    let fill_x0:    f32 = cx_px.min(pip_x_px);
    let fill_x1:    f32 = cx_px.max(pip_x_px);

    let min_x: usize = (cx_px - bar_half_w - 2.5).floor().max(0.0) as usize;
    let max_x: usize = ((cx_px + bar_half_w + 2.5).ceil().max(0.0) as usize).min(width_px.saturating_sub(1));
    let min_y: usize = (cy_px - bar_half_h - 2.5).floor().max(0.0) as usize;
    let max_y: usize = ((cy_px + bar_half_h + 2.5).ceil().max(0.0) as usize).min(height_px.saturating_sub(1));

    if min_x > max_x || min_y > max_y {
        return DirtyRect::Empty();
    }

    for y_px in min_y..=max_y {
        let row_offset: usize = y_px * width_px;
        let fy_px:      f32   = (y_px as f32) + 0.5;
        let dy_px:      f32   = fy_px - cy_px;

        for x_px in min_x..=max_x {
            let fx_px:   f32 = (x_px as f32) + 0.5;
            let sd_box:  f32 = SdRoundedBox(fx_px - cx_px, dy_px, bar_half_w, bar_half_h, bar_half_h);
            let rim_cov: f32 = (0.5 - (sd_box - 1.0)).clamp(0.0, 1.0);

            if rim_cov < EPSILON_F32 {
                continue;
            }

            let     idx:    usize = row_offset + x_px;
            let mut color:  u32   = BlendPixel(pixels[idx], PHASE_TRACK_RIM_RGB, rim_cov);
            let     in_cov: f32   = (0.5 - sd_box).clamp(0.0, 1.0);

            if in_cov > EPSILON_F32 {
                let mut inner_rgb: u32 = PHASE_TRACK_BG_RGB;

                if fx_px >= fill_x0 && fx_px <= fill_x1 && (fill_x1 - fill_x0) > 0.5 {
                    inner_rgb = BlendPixel(inner_rgb, fill_rgb, 0.85);
                }

                let pip_dist: f32 = (fx_px - pip_x_px).abs();
                if pip_dist < 1.8 {
                    let pip_cov: f32 = (1.0 - (pip_dist / 1.8)).clamp(0.0, 1.0);
                    inner_rgb = BlendPixel(inner_rgb, PHASE_PIP_RGB, pip_cov);
                }

                let zero_dist: f32 = (fx_px - cx_px).abs();
                if zero_dist < 0.9 {
                    inner_rgb = BlendPixel(inner_rgb, PHASE_ZERO_TICK_RGB, 0.85);
                }

                color = BlendPixel(color, inner_rgb, in_cov);
            }

            pixels[idx] = color;
        }
    }

    DirtyRect { min_x, min_y, max_x, max_y, valid: true }
}