use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::{copy_nonoverlapping, null_mut};

use windows_sys::Win32::Foundation::{BOOL, HWND};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, FF_SWISS, FW_SEMIBOLD, GdiFlush, GetDC, HBITMAP, HDC,
    HFONT, HGDIOBJ, OUT_TT_PRECIS, RGBQUAD, ReleaseDC, SRCCOPY, SelectObject,
};

use crate::ballistics::{ClipLedState, MeterMode};
use crate::config::{
    DialPalette, DialTheme, LayoutMode, MAX_CANVAS_HEIGHT_PX, MAX_CANVAS_WIDTH_PX,
    ResolveDialPalette,
};
use crate::dial::BakeBackdrop;
use crate::geometry::{ComputeLayout, StereoLayout};
use crate::needle::{RenderGhostNeedle, RenderNeedle, RenderSecondaryNeedle};
use crate::overlay::{RenderClipLed, RenderNumericReadout, RenderPhaseStrip};
use crate::scale::ScaleRange;

const DIM_ACTIVE_EPSILON: f32 = 0.002;
const DIM_DROP_R:         f32 = 0.50;
const DIM_DROP_G:         f32 = 0.56;
const DIM_DROP_B:         f32 = 0.64;

#[derive(Clone, Copy)]
pub struct DirtyRect {
    pub min_x: usize,
    pub min_y: usize,
    pub max_x: usize,
    pub max_y: usize,
    pub valid: bool,
}

impl DirtyRect {
    pub fn Empty() -> Self {
        Self { min_x: 0, min_y: 0, max_x: 0, max_y: 0, valid: false }
    }

    pub fn ContainsPoint(&self, x_px: i32, y_px: i32) -> bool {
        if !self.valid || x_px < 0 || y_px < 0 {
            return false;
        }
        let ux: usize = x_px as usize;
        let uy: usize = y_px as usize;
        ux >= self.min_x && ux <= self.max_x && uy >= self.min_y && uy <= self.max_y
    }
}

pub struct DirtyBatch {
    pub rects: [DirtyRect; 7],
}

#[derive(Clone, Copy)]
pub struct FrameVisuals {
    pub theme:            DialTheme,
    pub left_vu_norm:     f32,
    pub right_vu_norm:    f32,
    pub show_ghost:       bool,
    pub left_ghost_norm:  f32,
    pub right_ghost_norm: f32,
    pub show_clip_led:    bool,
    pub left_led:         ClipLedState,
    pub right_led:        ClipLedState,
    pub show_phase_strip: bool,
    pub phase_corr:       f32,
    pub show_numeric:     bool,
    pub is_lufs_units:    bool,
    pub live_l_tdb:       i32,
    pub live_r_tdb:       i32,
    pub peak_l_tdb:       i32,
    pub peak_r_tdb:       i32,
    pub dim_amount:       f32,
}

pub struct DibBuffer {
    pub mem_dc:    HDC,
    pub bitmap:    HBITMAP,
    pub old_obj:   HGDIOBJ,
    pub pixel_ptr: *mut u32,
    pub width_px:  u32,
    pub height_px: u32,
}

pub struct SurfacePair {
    pub backdrop:            DibBuffer,
    pub front:               DibBuffer,
    pub layout:              StereoLayout,
    pub numeric_font:        HFONT,
    pub last_dim_amount:     f32,
    pub prev_left_rect:      DirtyRect,
    pub prev_right_rect:     DirtyRect,
    pub prev_left_led_rect:  DirtyRect,
    pub prev_right_led_rect: DirtyRect,
    pub prev_phase_rect:     DirtyRect,
    pub prev_left_num_rect:  DirtyRect,
    pub prev_right_num_rect: DirtyRect,
}

pub fn InitDibBuffer() -> DibBuffer {
    DibBuffer {
        mem_dc:    null_mut(),
        bitmap:    null_mut(),
        old_obj:   null_mut(),
        pixel_ptr: null_mut(),
        width_px:  0,
        height_px: 0,
    }
}

pub fn InitSurfacePair() -> SurfacePair {
    SurfacePair {
        backdrop:            InitDibBuffer(),
        front:               InitDibBuffer(),
        layout:              ComputeLayout(560, 210, LayoutMode::HorizontalStereo),
        numeric_font:        null_mut(),
        last_dim_amount:     0.0,
        prev_left_rect:      DirtyRect::Empty(),
        prev_right_rect:     DirtyRect::Empty(),
        prev_left_led_rect:  DirtyRect::Empty(),
        prev_right_led_rect: DirtyRect::Empty(),
        prev_phase_rect:     DirtyRect::Empty(),
        prev_left_num_rect:  DirtyRect::Empty(),
        prev_right_num_rect: DirtyRect::Empty(),
    }
}

fn ClearTrackedDirtyRects(surfaces: &mut SurfacePair) {
    surfaces.last_dim_amount     = 0.0;
    surfaces.prev_left_rect      = DirtyRect::Empty();
    surfaces.prev_right_rect     = DirtyRect::Empty();
    surfaces.prev_left_led_rect  = DirtyRect::Empty();
    surfaces.prev_right_led_rect = DirtyRect::Empty();
    surfaces.prev_phase_rect     = DirtyRect::Empty();
    surfaces.prev_left_num_rect  = DirtyRect::Empty();
    surfaces.prev_right_num_rect = DirtyRect::Empty();
}

fn DestroyNumericFont(surfaces: &mut SurfacePair) {
    if !surfaces.numeric_font.is_null() {
        unsafe { let _ = DeleteObject(surfaces.numeric_font as HGDIOBJ); }
        surfaces.numeric_font = null_mut();
    }
}

fn RebuildNumericFont(surfaces: &mut SurfacePair) {
    DestroyNumericFont(surfaces);
    let font_h_px: i32 = (surfaces.layout.left_bay.bay_h_px * 0.068).clamp(9.0, 18.0) as i32;
    surfaces.numeric_font = unsafe {
        CreateFontW(
            -font_h_px,
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH as u32) | (FF_SWISS as u32),
            wide_ptr!("Consolas"),
        )
    };
}

pub fn DestroyDibBuffer(buf: &mut DibBuffer) {
    if !buf.mem_dc.is_null() {
        if !buf.old_obj.is_null() {
            unsafe { let _ = SelectObject(buf.mem_dc, buf.old_obj); }
            buf.old_obj = null_mut();
        }
        if !buf.bitmap.is_null() {
            unsafe { let _ = DeleteObject(buf.bitmap as HGDIOBJ); }
            buf.bitmap = null_mut();
        }
        unsafe { let _ = DeleteDC(buf.mem_dc); }
        buf.mem_dc = null_mut();
    }

    buf.pixel_ptr = null_mut();
    buf.width_px  = 0;
    buf.height_px = 0;
}

pub fn DestroySurfaces(surfaces: &mut SurfacePair) {
    DestroyNumericFont(surfaces);
    DestroyDibBuffer(&mut surfaces.backdrop);
    DestroyDibBuffer(&mut surfaces.front);
    ClearTrackedDirtyRects(surfaces);
}

pub fn CreateDibBuffer(hwnd: HWND, buf: &mut DibBuffer, width_px: u32, height_px: u32) -> bool {
    DestroyDibBuffer(buf);

    let screen_dc: HDC = unsafe { GetDC(hwnd) };
    if screen_dc.is_null() {
        return false;
    }

    let mem_dc: HDC = unsafe { CreateCompatibleDC(screen_dc) };
    let _rel:   i32 = unsafe { ReleaseDC(hwnd, screen_dc) };
    if mem_dc.is_null() {
        return false;
    }

    let bmi: BITMAPINFO = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize:          size_of::<BITMAPINFOHEADER>() as u32,
            biWidth:         width_px as i32,
            biHeight:        -(height_px as i32),
            biPlanes:        1,
            biBitCount:      32,
            biCompression:   BI_RGB,
            biSizeImage:     0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed:       0,
            biClrImportant:  0,
        },
        bmiColors: [RGBQUAD { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbReserved: 0 }],
    };

    let mut bits_ptr: *mut c_void = null_mut();
    let     bitmap:   HBITMAP     = unsafe {
        CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, null_mut(), 0)
    };

    if bitmap.is_null() || bits_ptr.is_null() {
        unsafe { let _ = DeleteDC(mem_dc); }
        return false;
    }

    buf.old_obj   = unsafe { SelectObject(mem_dc, bitmap as HGDIOBJ) };
    buf.mem_dc    = mem_dc;
    buf.bitmap    = bitmap;
    buf.pixel_ptr = bits_ptr.cast::<u32>();
    buf.width_px  = width_px;
    buf.height_px = height_px;

    true
}

fn CopyFullBackdropToFront(surfaces: &mut SurfacePair) {
    if surfaces.backdrop.pixel_ptr.is_null() || surfaces.front.pixel_ptr.is_null() {
        return;
    }

    let _flush:      BOOL  = unsafe { GdiFlush() };
    let pixel_count: usize = (surfaces.front.width_px as usize).saturating_mul(surfaces.front.height_px as usize);
    unsafe {
        copy_nonoverlapping(surfaces.backdrop.pixel_ptr, surfaces.front.pixel_ptr, pixel_count);
    }
    ClearTrackedDirtyRects(surfaces);
}

fn RestoreDirtyRect(surfaces: &mut SurfacePair, rect: DirtyRect) {
    if !rect.valid || surfaces.backdrop.pixel_ptr.is_null() || surfaces.front.pixel_ptr.is_null() {
        return;
    }

    let width_px:  usize = surfaces.front.width_px as usize;
    let height_px: usize = surfaces.front.height_px as usize;
    let min_x:     usize = rect.min_x.min(width_px.saturating_sub(1));
    let max_x:     usize = rect.max_x.min(width_px.saturating_sub(1));
    let min_y:     usize = rect.min_y.min(height_px.saturating_sub(1));
    let max_y:     usize = rect.max_y.min(height_px.saturating_sub(1));

    if min_x > max_x || min_y > max_y {
        return;
    }

    let span_px: usize = (max_x - min_x) + 1;
    for y_px in min_y..=max_y {
        let offset: usize = (y_px * width_px) + min_x;
        unsafe {
            copy_nonoverlapping(
                surfaces.backdrop.pixel_ptr.add(offset),
                surfaces.front.pixel_ptr.add(offset),
                span_px,
            );
        }
    }
}

fn UnionDirtyRect(a: DirtyRect, b: DirtyRect) -> DirtyRect {
    if !a.valid { return b; }
    if !b.valid { return a; }
    DirtyRect {
        min_x: a.min_x.min(b.min_x),
        min_y: a.min_y.min(b.min_y),
        max_x: a.max_x.max(b.max_x),
        max_y: a.max_y.max(b.max_y),
        valid: true,
    }
}

fn CombineClipLeds(a: ClipLedState, b: ClipLedState) -> ClipLedState {
    if a == ClipLedState::ClipLatched || b == ClipLedState::ClipLatched {
        ClipLedState::ClipLatched
    } else if a == ClipLedState::WarnAmber || b == ClipLedState::WarnAmber {
        ClipLedState::WarnAmber
    } else {
        ClipLedState::Off
    }
}

fn ApplyLampDimFull(pixels: &mut [u32], raw_dim: f32) {
    let dim:   f32 = raw_dim.clamp(0.0, 1.0);
    let sr_q8: u32 = (((1.0 - (DIM_DROP_R * dim)) * 256.0) + 0.5) as u32;
    let sg_q8: u32 = (((1.0 - (DIM_DROP_G * dim)) * 256.0) + 0.5) as u32;
    let sb_q8: u32 = (((1.0 - (DIM_DROP_B * dim)) * 256.0) + 0.5) as u32;

    for idx in 0..pixels.len() {
        let rgb: u32 = pixels[idx];
        let r:   u32 = (((rgb >> 16) & 0xFF) * sr_q8) >> 8;
        let g:   u32 = (((rgb >> 8) & 0xFF) * sg_q8) >> 8;
        let b:   u32 = ((rgb & 0xFF) * sb_q8) >> 8;
        pixels[idx]  = (r << 16) | (g << 8) | b;
    }
}

fn RenderNeedlesForLayout(
    front_px:  &mut [u32],
    width_px:  usize,
    height_px: usize,
    layout:    &StereoLayout,
    pal:       &DialPalette,
    vis:       &FrameVisuals,
) -> (DirtyRect, DirtyRect) {
    match layout.mode {
        LayoutMode::HorizontalStereo | LayoutMode::VerticalStack => {
            let gh_l: DirtyRect = if vis.show_ghost {
                RenderGhostNeedle(front_px, width_px, height_px, &layout.left_bay, pal, vis.left_ghost_norm)
            } else {
                DirtyRect::Empty()
            };
            let gh_r: DirtyRect = if vis.show_ghost {
                RenderGhostNeedle(front_px, width_px, height_px, &layout.right_bay, pal, vis.right_ghost_norm)
            } else {
                DirtyRect::Empty()
            };
            let nd_l: DirtyRect = RenderNeedle(front_px, width_px, height_px, &layout.left_bay,  pal, vis.left_vu_norm);
            let nd_r: DirtyRect = RenderNeedle(front_px, width_px, height_px, &layout.right_bay, pal, vis.right_vu_norm);
            (UnionDirtyRect(gh_l, nd_l), UnionDirtyRect(gh_r, nd_r))
        }
        LayoutMode::SingleMono => {
            let mono_vu:    f32       = 0.5 * (vis.left_vu_norm + vis.right_vu_norm);
            let mono_ghost: f32       = vis.left_ghost_norm.max(vis.right_ghost_norm);
            let gh:         DirtyRect = if vis.show_ghost {
                RenderGhostNeedle(front_px, width_px, height_px, &layout.left_bay, pal, mono_ghost)
            } else {
                DirtyRect::Empty()
            };
            let nd: DirtyRect = RenderNeedle(front_px, width_px, height_px, &layout.left_bay, pal, mono_vu);
            (UnionDirtyRect(gh, nd), DirtyRect::Empty())
        }
        LayoutMode::SingleDualNeedle => {
            let gh_l: DirtyRect = if vis.show_ghost {
                RenderGhostNeedle(front_px, width_px, height_px, &layout.left_bay, pal, vis.left_ghost_norm)
            } else {
                DirtyRect::Empty()
            };
            let gh_r: DirtyRect = if vis.show_ghost {
                RenderGhostNeedle(front_px, width_px, height_px, &layout.left_bay, pal, vis.right_ghost_norm)
            } else {
                DirtyRect::Empty()
            };
            let nd_r:   DirtyRect = RenderSecondaryNeedle(front_px, width_px, height_px, &layout.left_bay, pal, vis.right_vu_norm);
            let nd_l:   DirtyRect = RenderNeedle(front_px, width_px, height_px, &layout.left_bay, pal, vis.left_vu_norm);
            let merged: DirtyRect = UnionDirtyRect(UnionDirtyRect(gh_l, gh_r), UnionDirtyRect(nd_r, nd_l));
            (merged, DirtyRect::Empty())
        }
    }
}

fn RenderLedsForLayout(
    front_px:  &mut [u32],
    width_px:  usize,
    height_px: usize,
    layout:    &StereoLayout,
    vis:       &FrameVisuals,
) -> (DirtyRect, DirtyRect) {
    if !vis.show_clip_led {
        return (DirtyRect::Empty(), DirtyRect::Empty());
    }

    if layout.bay_count >= 2 {
        let ll: DirtyRect = RenderClipLed(front_px, width_px, height_px, &layout.left_bay, vis.left_led);
        let lr: DirtyRect = RenderClipLed(front_px, width_px, height_px, &layout.right_bay, vis.right_led);
        (ll, lr)
    } else {
        let led: ClipLedState = CombineClipLeds(vis.left_led, vis.right_led);
        let ld:  DirtyRect    = RenderClipLed(front_px, width_px, height_px, &layout.left_bay, led);
        (ld, DirtyRect::Empty())
    }
}

fn RenderNumericForLayout(
    hdc:       HDC,
    font:      HFONT,
    width_px:  usize,
    height_px: usize,
    layout:    &StereoLayout,
    pal:       &DialPalette,
    vis:       &FrameVisuals,
) -> (DirtyRect, DirtyRect) {
    if !vis.show_numeric {
        return (DirtyRect::Empty(), DirtyRect::Empty());
    }

    if layout.bay_count >= 2 {
        let nl: DirtyRect = RenderNumericReadout(
            hdc, font, width_px, height_px, &layout.left_bay, pal, vis.live_l_tdb, vis.peak_l_tdb, vis.is_lufs_units,
        );
        let nr: DirtyRect = RenderNumericReadout(
            hdc, font, width_px, height_px, &layout.right_bay, pal, vis.live_r_tdb, vis.peak_r_tdb, vis.is_lufs_units,
        );
        (nl, nr)
    } else {
        let live_max: i32       = vis.live_l_tdb.max(vis.live_r_tdb);
        let peak_max: i32       = vis.peak_l_tdb.max(vis.peak_r_tdb);
        let nl:       DirtyRect = RenderNumericReadout(
            hdc, font, width_px, height_px, &layout.left_bay, pal, live_max, peak_max, vis.is_lufs_units,
        );
        (nl, DirtyRect::Empty())
    }
}

pub fn ResizeSurfaces(
    hwnd:        HWND,
    surfaces:    &mut SurfacePair,
    raw_w_px:    u32,
    raw_h_px:    u32,
    theme:       DialTheme,
    layout_mode: LayoutMode,
    is_mid_side: bool,
    meter_mode:  MeterMode,
    scale_range: ScaleRange,
    use_ssaa:    bool,
) -> bool {
    let width_px:  u32 = raw_w_px.min(MAX_CANVAS_WIDTH_PX);
    let height_px: u32 = raw_h_px.min(MAX_CANVAS_HEIGHT_PX);

    if width_px == 0 || height_px == 0 {
        return false;
    }

    let ok_back:  bool = CreateDibBuffer(hwnd, &mut surfaces.backdrop, width_px, height_px);
    let ok_front: bool = CreateDibBuffer(hwnd, &mut surfaces.front, width_px, height_px);

    if !ok_back || !ok_front {
        DestroySurfaces(surfaces);
        return false;
    }

    surfaces.layout = ComputeLayout(width_px, height_px, layout_mode);
    RebuildNumericFont(surfaces);
    BakeBackdrop(
        hwnd,
        &mut surfaces.backdrop,
        &surfaces.layout,
        theme,
        is_mid_side,
        meter_mode,
        scale_range,
        use_ssaa,
    );
    CopyFullBackdropToFront(surfaces);

    true
}

pub fn RebakeSurfaces(
    hwnd:        HWND,
    surfaces:    &mut SurfacePair,
    theme:       DialTheme,
    is_mid_side: bool,
    meter_mode:  MeterMode,
    scale_range: ScaleRange,
    use_ssaa:    bool,
) {
    if surfaces.backdrop.pixel_ptr.is_null() || surfaces.front.pixel_ptr.is_null() {
        return;
    }

    BakeBackdrop(
        hwnd,
        &mut surfaces.backdrop,
        &surfaces.layout,
        theme,
        is_mid_side,
        meter_mode,
        scale_range,
        use_ssaa,
    );
    CopyFullBackdropToFront(surfaces);
}

pub fn CompositeDirtyFrame(surfaces: &mut SurfacePair, vis: &FrameVisuals) -> DirtyBatch {
    let empty_batch: DirtyBatch = DirtyBatch { rects: [DirtyRect::Empty(); 7] };
    if surfaces.backdrop.pixel_ptr.is_null() || surfaces.front.pixel_ptr.is_null() {
        return empty_batch;
    }

    let width_px:         usize        = surfaces.front.width_px as usize;
    let height_px:        usize        = surfaces.front.height_px as usize;
    let pixel_count:      usize        = width_px.saturating_mul(height_px);
    let layout:           StereoLayout = surfaces.layout;
    let pal:              DialPalette  = ResolveDialPalette(vis.theme);
    let front_dc:         HDC          = surfaces.front.mem_dc;
    let num_font:         HFONT        = surfaces.numeric_font;
    let pixel_ptr:        *mut u32     = surfaces.front.pixel_ptr;
    let dim_clamped:      f32          = vis.dim_amount.clamp(0.0, 1.0);
    let is_dimmed:        bool         = dim_clamped > DIM_ACTIVE_EPSILON;
    let full_frame_dirty: bool         = (dim_clamped - surfaces.last_dim_amount).abs() > DIM_ACTIVE_EPSILON;

    if full_frame_dirty || is_dimmed {
        CopyFullBackdropToFront(surfaces);

        let (new_l, new_r): (DirtyRect, DirtyRect) = {
            let front_px: &mut [u32] = unsafe { core::slice::from_raw_parts_mut(pixel_ptr, pixel_count) };
            RenderNeedlesForLayout(front_px, width_px, height_px, &layout, &pal, vis)
        };

        let (new_num_l, new_num_r): (DirtyRect, DirtyRect) = RenderNumericForLayout(
            front_dc, num_font, width_px, height_px, &layout, &pal, vis,
        );

        if vis.show_numeric {
            let _flush: BOOL = unsafe { GdiFlush() };
        }

        let (new_led_l, new_led_r, new_phase): (DirtyRect, DirtyRect, DirtyRect) = {
            let front_px: &mut [u32] = unsafe { core::slice::from_raw_parts_mut(pixel_ptr, pixel_count) };
            if is_dimmed {
                ApplyLampDimFull(front_px, dim_clamped);
            }
            let (ll, lr): (DirtyRect, DirtyRect) = RenderLedsForLayout(front_px, width_px, height_px, &layout, vis);
            let ph:       DirtyRect              = if vis.show_phase_strip {
                RenderPhaseStrip(front_px, width_px, height_px, &pal, layout.chassis_margin_px, vis.phase_corr)
            } else {
                DirtyRect::Empty()
            };
            (ll, lr, ph)
        };

        surfaces.last_dim_amount     = dim_clamped;
        surfaces.prev_left_rect      = new_l;
        surfaces.prev_right_rect     = new_r;
        surfaces.prev_left_led_rect  = new_led_l;
        surfaces.prev_right_led_rect = new_led_r;
        surfaces.prev_phase_rect     = new_phase;
        surfaces.prev_left_num_rect  = new_num_l;
        surfaces.prev_right_num_rect = new_num_r;

        let full_rect: DirtyRect = DirtyRect {
            min_x: 0,
            min_y: 0,
            max_x: width_px.saturating_sub(1),
            max_y: height_px.saturating_sub(1),
            valid: width_px > 0 && height_px > 0,
        };

        return DirtyBatch {
            rects: [
                full_rect,
                DirtyRect::Empty(),
                DirtyRect::Empty(),
                DirtyRect::Empty(),
                DirtyRect::Empty(),
                DirtyRect::Empty(),
                DirtyRect::Empty(),
            ],
        };
    }

    if vis.show_numeric || surfaces.prev_left_num_rect.valid || surfaces.prev_right_num_rect.valid {
        let _flush: BOOL = unsafe { GdiFlush() };
    }

    let old_l:     DirtyRect = surfaces.prev_left_rect;
    let old_r:     DirtyRect = surfaces.prev_right_rect;
    let old_led_l: DirtyRect = surfaces.prev_left_led_rect;
    let old_led_r: DirtyRect = surfaces.prev_right_led_rect;
    let old_phase: DirtyRect = surfaces.prev_phase_rect;
    let old_num_l: DirtyRect = surfaces.prev_left_num_rect;
    let old_num_r: DirtyRect = surfaces.prev_right_num_rect;

    RestoreDirtyRect(surfaces, old_l);
    RestoreDirtyRect(surfaces, old_r);
    RestoreDirtyRect(surfaces, old_led_l);
    RestoreDirtyRect(surfaces, old_led_r);
    RestoreDirtyRect(surfaces, old_phase);
    RestoreDirtyRect(surfaces, old_num_l);
    RestoreDirtyRect(surfaces, old_num_r);

    let (new_l, new_r, new_led_l, new_led_r, new_phase): (DirtyRect, DirtyRect, DirtyRect, DirtyRect, DirtyRect) = {
        let front_px: &mut [u32] = unsafe { core::slice::from_raw_parts_mut(pixel_ptr, pixel_count) };
        let (nl, nr): (DirtyRect, DirtyRect) = RenderNeedlesForLayout(front_px, width_px, height_px, &layout, &pal, vis);
        let (ll, lr): (DirtyRect, DirtyRect) = RenderLedsForLayout(front_px, width_px, height_px, &layout, vis);
        let ph:       DirtyRect              = if vis.show_phase_strip {
            RenderPhaseStrip(front_px, width_px, height_px, &pal, layout.chassis_margin_px, vis.phase_corr)
        } else {
            DirtyRect::Empty()
        };
        (nl, nr, ll, lr, ph)
    };

    let (new_num_l, new_num_r): (DirtyRect, DirtyRect) = RenderNumericForLayout(
        front_dc, num_font, width_px, height_px, &layout, &pal, vis,
    );

    surfaces.last_dim_amount     = 0.0;
    surfaces.prev_left_rect      = new_l;
    surfaces.prev_right_rect     = new_r;
    surfaces.prev_left_led_rect  = new_led_l;
    surfaces.prev_right_led_rect = new_led_r;
    surfaces.prev_phase_rect     = new_phase;
    surfaces.prev_left_num_rect  = new_num_l;
    surfaces.prev_right_num_rect = new_num_r;

    DirtyBatch {
        rects: [
            UnionDirtyRect(old_l,     new_l),
            UnionDirtyRect(old_r,     new_r),
            UnionDirtyRect(old_led_l, new_led_l),
            UnionDirtyRect(old_led_r, new_led_r),
            UnionDirtyRect(old_phase, new_phase),
            UnionDirtyRect(old_num_l, new_num_l),
            UnionDirtyRect(old_num_r, new_num_r),
        ],
    }
}

pub fn PresentDirtyBatch(target_dc: HDC, surfaces: &SurfacePair, batch: &DirtyBatch) {
    let fb: &DibBuffer = &surfaces.front;
    if target_dc.is_null() || fb.mem_dc.is_null() {
        return;
    }

    for rect in batch.rects.iter() {
        if !rect.valid {
            continue;
        }
        let w_px: i32  = ((rect.max_x - rect.min_x) + 1) as i32;
        let h_px: i32  = ((rect.max_y - rect.min_y) + 1) as i32;
        let _ok:  BOOL = unsafe {
            BitBlt(
                target_dc,
                rect.min_x as i32,
                rect.min_y as i32,
                w_px,
                h_px,
                fb.mem_dc,
                rect.min_x as i32,
                rect.min_y as i32,
                SRCCOPY,
            )
        };
    }
}

pub fn PresentFrontBuffer(target_dc: HDC, surfaces: &SurfacePair) {
    let fb: &DibBuffer = &surfaces.front;
    if target_dc.is_null() || fb.mem_dc.is_null() || fb.width_px == 0 || fb.height_px == 0 {
        return;
    }

    let _ok: BOOL = unsafe {
        BitBlt(target_dc, 0, 0, fb.width_px as i32, fb.height_px as i32, fb.mem_dc, 0, 0, SRCCOPY)
    };
}