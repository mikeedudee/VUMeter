use windows_sys::Win32::Foundation::{BOOL, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DeleteObject, FF_SWISS, FW_NORMAL, FW_SEMIBOLD, GdiFlush, HDC, HFONT, HGDIOBJ, OUT_TT_PRECIS,
    SelectObject, SetBkMode, SetTextAlign, SetTextColor, TA_BASELINE, TA_CENTER, TA_LEFT, TA_RIGHT,
    TRANSPARENT, TextOutW,
};

use crate::ballistics::MeterMode;
use crate::config::{
    DialPalette, DialTheme, EPSILON_F32, EncodeAsciiToStackWide, LayoutMode, ResolveDialPalette,
};
use crate::framebuffer::{CreateDibBuffer, DestroyDibBuffer, DibBuffer, InitDibBuffer};
use crate::geometry::{
    BayMetrics, ComputeLayout, EvalApertureSdf, NormToAngleRad, PolarToPoint, StereoLayout,
};
use crate::raster::{BlendPixel, DrawAaArc, DrawAaSegment};
use crate::scale::{
    GetMajorTick, GetMinorTick, MajorTickCount, MinorTickCount, ScaleFaceplateSpec, ScaleMajorTick,
    ScaleMinorTick, ScaleRange, ScaleUnitMark, ScaleZeroNorm,
};

fn SampleBayBackdropPixel(bay: &BayMetrics, pal: &DialPalette, x_px: f32, y_px: f32) -> u32 {
    let sd_px:        f32 = EvalApertureSdf(bay, x_px, y_px);
    let rim_outer_px: f32 = (bay.bay_h_px * 0.015).max(2.4);

    if sd_px > rim_outer_px {
        return pal.chassis_rgb;
    }

    if sd_px > 0.0 {
        let rim_peak_px: f32 = rim_outer_px * 0.40;
        let rim_span_px: f32 = (rim_outer_px * 0.50).max(EPSILON_F32);
        let rim_t:       f32 = (1.0 - ((sd_px - rim_peak_px).abs() / rim_span_px)).clamp(0.0, 1.0);
        return BlendPixel(pal.bezel_dark_rgb, pal.bezel_rim_rgb, rim_t * 0.82);
    }

    let     nx:       f32 = (x_px - bay.cx_px) / bay.half_w_px.max(1.0);
    let     ny:       f32 = (y_px - (bay.cy_px + (bay.half_h_px * 0.25))) / bay.half_h_px.max(1.0);
    let     vignette: f32 = (((nx * nx) + (ny * ny)).sqrt() * 0.65).clamp(0.0, 1.0);
    let mut rgb:      u32 = BlendPixel(pal.dial_center_rgb, pal.dial_edge_rgb, vignette);

    let edge_depth_px: f32 = -sd_px;
    let top_dist_px:   f32 = (y_px - bay.y0_px).max(0.0);
    let top_ao:        f32 = (1.0 - (top_dist_px / (bay.bay_h_px * 0.14))).clamp(0.0, 1.0);
    let rim_ao:        f32 = (1.0 - (edge_depth_px / (bay.bay_h_px * 0.075))).clamp(0.0, 1.0);
    let shadow_alpha:  f32 = (top_ao * top_ao * 0.40).max(rim_ao * rim_ao * 0.28);

    rgb = BlendPixel(rgb, pal.shadow_rgb, shadow_alpha);

    let inner_lip_px: f32 = (bay.bay_h_px * 0.0065).max(1.1);
    if edge_depth_px < inner_lip_px {
        let border_mix: f32 = (1.0 - (edge_depth_px / inner_lip_px)).clamp(0.0, 1.0);
        rgb = BlendPixel(rgb, pal.bezel_dark_rgb, border_mix * 0.72);
    }

    rgb
}

fn RenderChassisAndBays(
    pixels:    &mut [u32],
    width_px:  usize,
    height_px: usize,
    layout:    &StereoLayout,
    pal:       &DialPalette,
) {
    let split_x_px:  f32  = 0.5 * (width_px as f32);
    let split_y_px:  f32  = 0.5 * (height_px as f32);
    let is_single:   bool = layout.bay_count < 2;
    let is_vertical: bool = layout.mode == LayoutMode::VerticalStack;

    for y_px in 0..height_px {
        let row_offset: usize = y_px * width_px;
        let fy_px:      f32   = (y_px as f32) + 0.5;

        for x_px in 0..width_px {
            let fx_px: f32         = (x_px as f32) + 0.5;
            let bay:   &BayMetrics = if is_single {
                &layout.left_bay
            } else if is_vertical {
                if fy_px < split_y_px { &layout.left_bay } else { &layout.right_bay }
            } else if fx_px < split_x_px {
                &layout.left_bay
            } else {
                &layout.right_bay
            };
            pixels[row_offset + x_px] = SampleBayBackdropPixel(bay, pal, fx_px, fy_px);
        }
    }
}

fn RenderScaleMarks(
    pixels:      &mut [u32],
    width_px:    usize,
    height_px:   usize,
    bay:         &BayMetrics,
    pal:         &DialPalette,
    scale_range: ScaleRange,
) {
    let start_rad:    f32   = NormToAngleRad(0.0);
    let zero_rad:     f32   = NormToAngleRad(ScaleZeroNorm(scale_range));
    let end_rad:      f32   = NormToAngleRad(1.0);
    let thin_half_px: f32   = (bay.bay_h_px * 0.0040).max(0.55);
    let red_half_px:  f32   = (bay.bay_h_px * 0.0145).max(1.60);
    let major_len_px: f32   = bay.bay_h_px * 0.055;
    let minor_len_px: f32   = bay.bay_h_px * 0.032;
    let major_cnt:    usize = MajorTickCount(scale_range);
    let minor_cnt:    usize = MinorTickCount(scale_range);

    DrawAaArc(pixels, width_px, height_px, bay, start_rad, zero_rad, bay.arc_r_px, thin_half_px, pal.ink_rgb);
    DrawAaArc(
        pixels,
        width_px,
        height_px,
        bay,
        zero_rad,
        end_rad,
        bay.arc_r_px - (red_half_px * 0.65),
        red_half_px,
        pal.red_rgb,
    );

    for idx in 0..major_cnt {
        let tick:         ScaleMajorTick = GetMajorTick(scale_range, idx);
        let angle_rad:    f32            = NormToAngleRad(tick.norm_pos);
        let (ax, ay):     (f32, f32)     = PolarToPoint(bay, angle_rad, bay.arc_r_px);
        let (bx, by):     (f32, f32)     = PolarToPoint(bay, angle_rad, bay.arc_r_px + major_len_px);
        let color_rgb:    u32            = if tick.is_red { pal.red_rgb } else { pal.ink_rgb };
        let tick_half_px: f32            = (bay.bay_h_px * 0.0046).max(0.60);

        DrawAaSegment(pixels, width_px, height_px, ax, ay, bx, by, tick_half_px, color_rgb);
    }

    for idx in 0..minor_cnt {
        let tick:         ScaleMinorTick = GetMinorTick(scale_range, idx);
        let angle_rad:    f32            = NormToAngleRad(tick.norm_pos);
        let (ax, ay):     (f32, f32)     = PolarToPoint(bay, angle_rad, bay.arc_r_px);
        let (bx, by):     (f32, f32)     = PolarToPoint(bay, angle_rad, bay.arc_r_px + minor_len_px);
        let color_rgb:    u32            = if tick.is_red { pal.red_rgb } else { pal.ink_rgb };
        let tick_half_px: f32            = (bay.bay_h_px * 0.0034).max(0.45);

        DrawAaSegment(pixels, width_px, height_px, ax, ay, bx, by, tick_half_px, color_rgb);
    }
}

fn DrawRotatedGdiText(
    hdc:         HDC,
    text:        &str,
    x_px:        i32,
    y_px:        i32,
    font_h_px:   i32,
    angle_tdeg:  i32,
    weight:      i32,
    align_flags: u32,
    color_bgr:   u32,
) {
    let mut wide_buf: [u16; 32] = [0u16; 32];
    let     char_len: usize     = EncodeAsciiToStackWide(text, &mut wide_buf);
    if char_len == 0 {
        return;
    }

    let font: HFONT = unsafe {
        CreateFontW(
            -font_h_px.max(6),
            0,
            angle_tdeg,
            angle_tdeg,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH as u32) | (FF_SWISS as u32),
            wide_ptr!("Arial"),
        )
    };

    if font.is_null() {
        return;
    }

    unsafe {
        let old_font: HGDIOBJ = SelectObject(hdc, font as HGDIOBJ);
        let _old_col: u32     = SetTextColor(hdc, color_bgr);
        let _old_aln: u32     = SetTextAlign(hdc, align_flags);
        let _txt_ok:  BOOL    = TextOutW(hdc, x_px, y_px, wide_buf.as_ptr(), char_len as i32);
        let _rest:    HGDIOBJ = SelectObject(hdc, old_font);
        let _del:     BOOL    = DeleteObject(font as HGDIOBJ);
    }
}

fn ResolveBayBadge(layout_mode: LayoutMode, is_left_bay: bool, is_mid_side: bool) -> &'static str {
    match layout_mode {
        LayoutMode::SingleMono => {
            if is_mid_side { "MID  (L+R)" } else { "MONO (L+R)" }
        }
        LayoutMode::SingleDualNeedle => {
            if is_mid_side { "MID / SIDE" } else { "DUAL  L / R" }
        }
        LayoutMode::HorizontalStereo | LayoutMode::VerticalStack => {
            if is_mid_side {
                if is_left_bay { "MID  (L+R)" } else { "SIDE (L-R)" }
            } else {
                "ERNEST TURNER"
            }
        }
    }
}

fn RenderDialTypography(
    hdc:         HDC,
    bay:         &BayMetrics,
    pal:         &DialPalette,
    layout_mode: LayoutMode,
    is_left_bay: bool,
    is_mid_side: bool,
    meter_mode:  MeterMode,
    scale_range: ScaleRange,
) {
    let _old_bk:    i32   = unsafe { SetBkMode(hdc, TRANSPARENT as i32) };
    let align_ctr:  u32   = (TA_CENTER as u32) | (TA_BASELINE as u32);
    let align_l:    u32   = (TA_LEFT as u32) | (TA_BASELINE as u32);
    let align_r:    u32   = (TA_RIGHT as u32) | (TA_BASELINE as u32);
    let num_h_px:   i32   = ((bay.bay_h_px * 0.074) + 0.5) as i32;
    let label_r_px: f32   = bay.arc_r_px + (bay.bay_h_px * 0.112);
    let zero_norm:  f32   = ScaleZeroNorm(scale_range);
    let major_cnt:  usize = MajorTickCount(scale_range);

    for idx in 0..major_cnt {
        let tick:        ScaleMajorTick = GetMajorTick(scale_range, idx);
        let angle_rad:   f32            = NormToAngleRad(tick.norm_pos);
        let (tx, ty):    (f32, f32)     = PolarToPoint(bay, angle_rad, label_r_px);
        let esc_tdeg:    i32            = (-angle_rad.to_degrees() * 10.0) as i32;
        let font_weight: i32            = if (tick.norm_pos - zero_norm).abs() < EPSILON_F32 {
            FW_SEMIBOLD as i32
        } else {
            FW_NORMAL as i32
        };

        DrawRotatedGdiText(hdc, tick.label, tx as i32, ty as i32, num_h_px, esc_tdeg, font_weight, align_ctr, pal.text_ink_bgr);
    }

    let unit_text:  &str       = if meter_mode == MeterMode::Standard { ScaleUnitMark(scale_range) } else { "LU" };
    let vu_h_px:    i32        = ((bay.bay_h_px * 0.088) + 0.5) as i32;
    let vu_r_px:    f32        = bay.arc_r_px + (bay.bay_h_px * 0.238);
    let vu_ang_rad: f32        = 0.595;
    let (lx, ly):   (f32, f32) = PolarToPoint(bay, -vu_ang_rad, vu_r_px);
    let (rx, ry):   (f32, f32) = PolarToPoint(bay, vu_ang_rad, vu_r_px);
    let vu_tdeg:    i32        = (vu_ang_rad.to_degrees() * 10.0) as i32;

    DrawRotatedGdiText(hdc, unit_text, lx as i32, ly as i32, vu_h_px, vu_tdeg,  FW_SEMIBOLD as i32, align_ctr, pal.text_ink_bgr);
    DrawRotatedGdiText(hdc, unit_text, rx as i32, ry as i32, vu_h_px, -vu_tdeg, FW_SEMIBOLD as i32, align_ctr, pal.text_ink_bgr);

    let badge_text: &str = ResolveBayBadge(layout_mode, is_left_bay, is_mid_side);
    let badge_h_px: i32  = ((bay.bay_h_px * 0.064) + 0.5) as i32;
    let badge_y_px: i32  = (bay.y1_px - (bay.bay_h_px * 0.300)) as i32;
    DrawRotatedGdiText(hdc, badge_text, bay.cx_px as i32, badge_y_px, badge_h_px, 0, FW_SEMIBOLD as i32, align_ctr, pal.text_muted_bgr);

    let spec_h_px:  i32  = ((bay.bay_h_px * 0.048) + 0.5).max(6.0) as i32;
    let left_x_px:  i32  = (bay.x0_px + (bay.bay_h_px * 0.088)) as i32;
    let right_x_px: i32  = (bay.x1_px - (bay.bay_h_px * 0.088)) as i32;
    let line_step:  i32  = ((bay.bay_h_px * 0.056) + 0.5).max(7.0) as i32;
    let row0_y_px:  i32  = (bay.y1_px - (bay.bay_h_px * 0.215)) as i32;
    let ref_label:  &str = match meter_mode {
        MeterMode::Standard      => ScaleFaceplateSpec(scale_range),
        MeterMode::LufsMomentary => "LUFS-M 400ms",
        MeterMode::LufsShortTerm => "LUFS-S 3.0s",
    };

    DrawRotatedGdiText(hdc, "MODEL 702",     left_x_px,  row0_y_px,                   spec_h_px, 0, FW_NORMAL as i32, align_l, pal.text_muted_bgr);
    DrawRotatedGdiText(hdc, "RECTIFIER",     left_x_px,  row0_y_px + line_step,       spec_h_px, 0, FW_NORMAL as i32, align_l, pal.text_muted_bgr);
    DrawRotatedGdiText(hdc, "USE EXT. UNIT", left_x_px,  row0_y_px + (2 * line_step), spec_h_px, 0, FW_NORMAL as i32, align_l, pal.text_muted_bgr);

    DrawRotatedGdiText(hdc, "SER. 2808739",  right_x_px, row0_y_px,                   spec_h_px, 0, FW_NORMAL as i32, align_r, pal.text_muted_bgr);
    DrawRotatedGdiText(hdc, ref_label,       right_x_px, row0_y_px + line_step,       spec_h_px, 0, FW_NORMAL as i32, align_r, pal.text_muted_bgr);
    DrawRotatedGdiText(hdc, "7500 OHM 1KHz", right_x_px, row0_y_px + (2 * line_step), spec_h_px, 0, FW_NORMAL as i32, align_r, pal.text_muted_bgr);
}

fn RenderBackdropDirect(
    buf:         &mut DibBuffer,
    layout:      &StereoLayout,
    pal:         &DialPalette,
    is_mid_side: bool,
    meter_mode:  MeterMode,
    scale_range: ScaleRange,
) {
    let _flush_pre: BOOL = unsafe { GdiFlush() };

    let width_px:    usize      = buf.width_px as usize;
    let height_px:   usize      = buf.height_px as usize;
    let pixel_count: usize      = width_px.saturating_mul(height_px);
    let pixels:      &mut [u32] = unsafe { core::slice::from_raw_parts_mut(buf.pixel_ptr, pixel_count) };

    RenderChassisAndBays(pixels, width_px, height_px, layout, pal);
    RenderScaleMarks(pixels, width_px, height_px, &layout.left_bay, pal, scale_range);
    if layout.bay_count >= 2 {
        RenderScaleMarks(pixels, width_px, height_px, &layout.right_bay, pal, scale_range);
    }

    RenderDialTypography(buf.mem_dc, &layout.left_bay, pal, layout.mode, true, is_mid_side, meter_mode, scale_range);
    if layout.bay_count >= 2 {
        RenderDialTypography(buf.mem_dc, &layout.right_bay, pal, layout.mode, false, is_mid_side, meter_mode, scale_range);
    }

    let _flush_post: BOOL = unsafe { GdiFlush() };
}

fn DownsampleBoxFilter(src: &DibBuffer, dst: &mut DibBuffer, scale: u32) {
    if scale == 0 || src.pixel_ptr.is_null() || dst.pixel_ptr.is_null() {
        return;
    }

    let dst_w:  usize      = dst.width_px as usize;
    let dst_h:  usize      = dst.height_px as usize;
    let src_w:  usize      = src.width_px as usize;
    let sc:     usize      = scale as usize;
    let area:   u32        = scale * scale;
    let half:   u32        = area / 2;
    let src_px: &[u32]     = unsafe { core::slice::from_raw_parts(src.pixel_ptr, src_w * (src.height_px as usize)) };
    let dst_px: &mut [u32] = unsafe { core::slice::from_raw_parts_mut(dst.pixel_ptr, dst_w * dst_h) };

    for dy in 0..dst_h {
        let sy_base: usize = dy * sc;
        let dst_row: usize = dy * dst_w;

        for dx in 0..dst_w {
            let     sx_base: usize = dx * sc;
            let mut sum_r:   u32   = half;
            let mut sum_g:   u32   = half;
            let mut sum_b:   u32   = half;

            for ky in 0..sc {
                let src_row: usize = (sy_base + ky) * src_w + sx_base;
                for kx in 0..sc {
                    let px: u32 = src_px[src_row + kx];
                    sum_r += (px >> 16) & 0xFF;
                    sum_g += (px >> 8) & 0xFF;
                    sum_b += px & 0xFF;
                }
            }

            dst_px[dst_row + dx] = ((sum_r / area) << 16) | ((sum_g / area) << 8) | (sum_b / area);
        }
    }
}

pub fn BakeBackdrop(
    hwnd:        HWND,
    backdrop:    &mut DibBuffer,
    layout:      &StereoLayout,
    theme:       DialTheme,
    is_mid_side: bool,
    meter_mode:  MeterMode,
    scale_range: ScaleRange,
    use_ssaa:    bool,
) {
    if backdrop.pixel_ptr.is_null() || backdrop.mem_dc.is_null() {
        return;
    }

    let pal:   DialPalette = ResolveDialPalette(theme);
    let area:  u32         = backdrop.width_px.saturating_mul(backdrop.height_px);
    let scale: u32         = if !use_ssaa {
        1
    } else if area <= 170_000 {
        4
    } else {
        3
    };

    if scale <= 1 {
        RenderBackdropDirect(backdrop, layout, &pal, is_mid_side, meter_mode, scale_range);
        return;
    }

    let     hi_w: u32       = backdrop.width_px * scale;
    let     hi_h: u32       = backdrop.height_px * scale;
    let mut hi:   DibBuffer = InitDibBuffer();

    if CreateDibBuffer(hwnd, &mut hi, hi_w, hi_h) {
        let hi_layout: StereoLayout = ComputeLayout(hi_w, hi_h, layout.mode);
        RenderBackdropDirect(&mut hi, &hi_layout, &pal, is_mid_side, meter_mode, scale_range);
        DownsampleBoxFilter(&hi, backdrop, scale);
        DestroyDibBuffer(&mut hi);
    } else {
        RenderBackdropDirect(backdrop, layout, &pal, is_mid_side, meter_mode, scale_range);
    }
}