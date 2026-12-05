use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{BOOL, TRUE};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, HBITMAP, HGDIOBJ, RGBQUAD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, HICON, ICONINFO,
};

use crate::raster::{BlendPixel, SdRoundedBox, SdTaperedSegment};

pub struct AppIcons {
    pub large: HICON,
    pub small: HICON,
}

fn SampleIconPixel(x_px: f32, y_px: f32, size_f: f32) -> u32 {
    let half_px:  f32 = 0.5 * size_f;
    let body_sd:  f32 = SdRoundedBox(x_px - half_px, y_px - half_px, half_px - 1.0, half_px - 1.0, size_f * 0.22);
    let body_cov: f32 = (0.5 - body_sd).clamp(0.0, 1.0);
    if body_cov <= 0.01 {
        return 0x0000_0000;
    }

    let mut rgb: u32 = 0x0018_1A1E;
    let face_sd: f32 = SdRoundedBox(
        x_px - half_px,
        y_px - (half_px * 0.96),
        half_px * 0.78,
        half_px * 0.66,
        size_f * 0.12,
    );

    if face_sd < 0.5 {
        let face_cov: f32 = (0.5 - face_sd).clamp(0.0, 1.0);
        rgb = BlendPixel(rgb, 0x00F4_F1E6, face_cov);

        let piv_x:   f32 = half_px;
        let piv_y:   f32 = size_f * 0.86;
        let dx:      f32 = x_px - piv_x;
        let dy:      f32 = y_px - piv_y;
        let dist:    f32 = ((dx * dx) + (dy * dy)).sqrt();
        let arc_r:   f32 = size_f * 0.50;
        let theta:   f32 = dx.atan2(-dy);
        let arc_w:   f32 = (size_f * 0.048).max(0.8);

        if theta >= -0.82 && theta <= 0.82 {
            let arc_cov: f32 = (0.5 - ((dist - arc_r).abs() - arc_w)).clamp(0.0, 1.0);
            if arc_cov > 0.01 {
                let arc_rgb: u32 = if theta > 0.30 { 0x00C8_3026 } else { 0x0034_383E };
                rgb = BlendPixel(rgb, arc_rgb, arc_cov);
            }
        }

        let ang:   f32 = 0.28;
        let tip_x: f32 = piv_x + (arc_r * 1.05 * ang.sin());
        let tip_y: f32 = piv_y - (arc_r * 1.05 * ang.cos());
        let nd_sd: f32 = SdTaperedSegment(x_px, y_px, piv_x, piv_y, tip_x, tip_y, size_f * 0.045, size_f * 0.025);
        let nd_cov: f32 = (0.5 - nd_sd).clamp(0.0, 1.0);
        if nd_cov > 0.01 {
            rgb = BlendPixel(rgb, 0x0014_161A, nd_cov);
        }

        if dist < size_f * 0.16 {
            let hub_cov: f32 = (0.5 - (dist - (size_f * 0.14))).clamp(0.0, 1.0);
            rgb = BlendPixel(rgb, 0x0018_1A1E, hub_cov);
        }
    }

    let alpha_u32: u32 = ((body_cov * 255.0) + 0.5) as u32;
    (alpha_u32.min(255) << 24) | (rgb & 0x00FF_FFFF)
}

fn BuildVuIcon(size_px: u32) -> HICON {
    let bmi: BITMAPINFO = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize:          size_of::<BITMAPINFOHEADER>() as u32,
            biWidth:         size_px as i32,
            biHeight:        -(size_px as i32),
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
    let     color_bm: HBITMAP     = unsafe {
        CreateDIBSection(null_mut(), &bmi, DIB_RGB_COLORS, &mut bits_ptr, null_mut(), 0)
    };
    if color_bm.is_null() || bits_ptr.is_null() {
        return null_mut();
    }

    let count:  usize      = (size_px as usize) * (size_px as usize);
    let pixels: &mut [u32] = unsafe { core::slice::from_raw_parts_mut(bits_ptr.cast::<u32>(), count) };
    let size_f: f32        = size_px as f32;

    for y_px in 0..(size_px as usize) {
        let row: usize = y_px * (size_px as usize);
        for x_px in 0..(size_px as usize) {
            pixels[row + x_px] = SampleIconPixel((x_px as f32) + 0.5, (y_px as f32) + 0.5, size_f);
        }
    }

    let mask_bm: HBITMAP = unsafe { CreateBitmap(size_px as i32, size_px as i32, 1, 1, null()) };
    if mask_bm.is_null() {
        unsafe { let _ = DeleteObject(color_bm as HGDIOBJ); }
        return null_mut();
    }

    let info: ICONINFO = ICONINFO {
        fIcon:    TRUE,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask:  mask_bm,
        hbmColor: color_bm,
    };

    let h_icon: HICON = unsafe { CreateIconIndirect(&info) };
    unsafe {
        let _ = DeleteObject(mask_bm as HGDIOBJ);
        let _ = DeleteObject(color_bm as HGDIOBJ);
    }

    h_icon
}

pub fn CreateAppIcons() -> AppIcons {
    AppIcons {
        large: BuildVuIcon(32),
        small: BuildVuIcon(16),
    }
}

pub fn DestroyAppIcons(icons: &mut AppIcons) {
    if !icons.large.is_null() {
        let _ok: BOOL = unsafe { DestroyIcon(icons.large) };
        icons.large = null_mut();
    }
    if !icons.small.is_null() {
        let _ok: BOOL = unsafe { DestroyIcon(icons.small) };
        icons.small = null_mut();
    }
}