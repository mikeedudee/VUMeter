#![allow(non_snake_case)]

use std::env;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

const EPSILON_F32: f32 = 1.0e-6;

fn SdRoundedBox(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx:      f32 = px.abs() - bx + r;
    let qy:      f32 = py.abs() - by + r;
    let out_x:   f32 = qx.max(0.0);
    let out_y:   f32 = qy.max(0.0);
    let outside: f32 = ((out_x * out_x) + (out_y * out_y)).sqrt();
    let inside:  f32 = qx.max(qy).min(0.0);
    outside + inside - r
}

fn SdSegment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax:   f32 = px - ax;
    let pay:   f32 = py - ay;
    let bax:   f32 = bx - ax;
    let bay:   f32 = by - ay;
    let denom: f32 = (bax * bax) + (bay * bay);
    let h:     f32 = if denom > EPSILON_F32 {
        (((pax * bax) + (pay * bay)) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx: f32 = pax - (bax * h);
    let dy: f32 = pay - (bay * h);
    ((dx * dx) + (dy * dy)).sqrt()
}

fn BlendOver(dst: [f32; 4], src: [f32; 3], raw_alpha: f32) -> [f32; 4] {
    let a:   f32 = raw_alpha.clamp(0.0, 1.0);
    let inv: f32 = 1.0 - a;
    [
        (src[0] * a) + (dst[0] * inv),
        (src[1] * a) + (dst[1] * inv),
        (src[2] * a) + (dst[2] * inv),
        a + (dst[3] * inv),
    ]
}

fn SampleIconPixel(u: f32, v: f32, aa: f32) -> [f32; 4] {
    let     cx:     f32 = u - 0.50;
    let     cy:     f32 = v - 0.50;
    let     sd_out: f32 = SdRoundedBox(cx, cy, 0.465, 0.465, 0.145);
    let     cov_ch: f32 = (0.5 - (sd_out / aa)).clamp(0.0, 1.0);
    if cov_ch <= EPSILON_F32 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let     chassis_rgb: [f32; 3] = [0.135, 0.148, 0.172];
    let     rim_rgb:     [f32; 3] = [0.360, 0.395, 0.445];
    let     rim_t:       f32      = (1.0 - ((sd_out + 0.020).abs() / 0.022)).clamp(0.0, 1.0);
    let     base_ch:     [f32; 3] = [
        chassis_rgb[0] + ((rim_rgb[0] - chassis_rgb[0]) * rim_t * 0.72),
        chassis_rgb[1] + ((rim_rgb[1] - chassis_rgb[1]) * rim_t * 0.72),
        chassis_rgb[2] + ((rim_rgb[2] - chassis_rgb[2]) * rim_t * 0.72),
    ];
    let mut col: [f32; 4] = [base_ch[0] * cov_ch, base_ch[1] * cov_ch, base_ch[2] * cov_ch, cov_ch];

    let sd_face:  f32 = SdRoundedBox(cx, cy, 0.375, 0.355, 0.088);
    let cov_face: f32 = (0.5 - (sd_face / aa)).clamp(0.0, 1.0);
    if cov_face > EPSILON_F32 {
        let     vig:   f32      = (((cx * cx) + ((cy - 0.08) * (cy - 0.08))).sqrt() * 1.45).clamp(0.0, 1.0);
        let     ivory: [f32; 3] = [
            0.965 - (0.105 * vig),
            0.935 - (0.125 * vig),
            0.845 - (0.155 * vig),
        ];
        let mut face: [f32; 3] = ivory;

        let px:     f32 = 0.50;
        let py:     f32 = 0.855;
        let dx:     f32 = u - px;
        let dy:     f32 = v - py;
        let dist:   f32 = ((dx * dx) + (dy * dy)).sqrt();
        let theta:  f32 = dx.atan2(-dy);
        let arc_r:  f32 = 0.445;

        let blk_err: f32 = ((theta - theta.clamp(-0.68, 0.20)).abs()) * arc_r;
        let blk_rad: f32 = (dist - arc_r).abs() - 0.017;
        let blk_cov: f32 = (0.5 - (blk_rad.max(blk_err) / aa)).clamp(0.0, 1.0);
        if blk_cov > EPSILON_F32 {
            let ink: [f32; 3] = [0.14, 0.13, 0.12];
            for ch in 0..3 { face[ch] = (face[ch] * (1.0 - blk_cov)) + (ink[ch] * blk_cov); }
        }

        let red_err: f32 = ((theta - theta.clamp(0.20, 0.68)).abs()) * arc_r;
        let red_rad: f32 = (dist - (arc_r - 0.008)).abs() - 0.028;
        let red_cov: f32 = (0.5 - (red_rad.max(red_err) / aa)).clamp(0.0, 1.0);
        if red_cov > EPSILON_F32 {
            let red: [f32; 3] = [0.82, 0.16, 0.14];
            for ch in 0..3 { face[ch] = (face[ch] * (1.0 - red_cov)) + (red[ch] * red_cov); }
        }

        let nd_ang: f32 = 0.27;
        let ax:     f32 = px + (0.11 * nd_ang.sin());
        let ay:     f32 = py - (0.11 * nd_ang.cos());
        let bx:     f32 = px + (0.53 * nd_ang.sin());
        let by:     f32 = py - (0.53 * nd_ang.cos());
        let nd_sd:  f32 = SdSegment(u, v, ax, ay, bx, by) - 0.024;
        let nd_cov: f32 = (0.5 - (nd_sd / aa)).clamp(0.0, 1.0);
        if nd_cov > EPSILON_F32 {
            let ink: [f32; 3] = [0.10, 0.10, 0.11];
            for ch in 0..3 { face[ch] = (face[ch] * (1.0 - nd_cov)) + (ink[ch] * nd_cov); }
        }

        let sh_sd:  f32 = dist - 0.165;
        let sh_cov: f32 = (0.5 - (sh_sd / aa)).clamp(0.0, 1.0);
        if sh_cov > EPSILON_F32 {
            let hub: [f32; 3] = [0.12, 0.13, 0.15];
            for ch in 0..3 { face[ch] = (face[ch] * (1.0 - sh_cov)) + (hub[ch] * sh_cov); }
        }

        let led_dx:  f32 = u - 0.775;
        let led_dy:  f32 = v - 0.255;
        let led_sd:  f32 = ((led_dx * led_dx) + (led_dy * led_dy)).sqrt() - 0.042;
        let led_cov: f32 = (0.5 - (led_sd / aa)).clamp(0.0, 1.0);
        if led_cov > EPSILON_F32 {
            let led: [f32; 3] = [0.92, 0.18, 0.15];
            for ch in 0..3 { face[ch] = (face[ch] * (1.0 - led_cov)) + (led[ch] * led_cov); }
        }

        col = BlendOver(col, face, cov_face);
    }

    col
}

fn EncodeIcoDibEntry(size_px: u32) -> Vec<u8> {
    let ss:         u32   = if size_px <= 48 { 4 } else { 2 };
    let inv_size:   f32   = 1.0 / (size_px as f32);
    let inv_ss:     f32   = 1.0 / (ss as f32);
    let inv_area:   f32   = 1.0 / ((ss * ss) as f32);
    let aa:         f32   = inv_size * 0.9;
    let xor_bytes:  u32   = size_px * size_px * 4;
    let and_stride: usize = (((size_px as usize) + 31) / 32) * 4;
    let and_bytes:  u32   = (and_stride as u32) * size_px;

    let mut blob: Vec<u8> = Vec::with_capacity((40 + xor_bytes + and_bytes) as usize);

    blob.extend_from_slice(&40u32.to_le_bytes());
    blob.extend_from_slice(&(size_px as i32).to_le_bytes());
    blob.extend_from_slice(&((size_px * 2) as i32).to_le_bytes());
    blob.extend_from_slice(&1u16.to_le_bytes());
    blob.extend_from_slice(&32u16.to_le_bytes());
    blob.extend_from_slice(&0u32.to_le_bytes());
    blob.extend_from_slice(&(xor_bytes + and_bytes).to_le_bytes());
    blob.extend_from_slice(&0i32.to_le_bytes());
    blob.extend_from_slice(&0i32.to_le_bytes());
    blob.extend_from_slice(&0u32.to_le_bytes());
    blob.extend_from_slice(&0u32.to_le_bytes());

    let mut and_mask: Vec<u8> = vec![0u8; and_bytes as usize];

    for row_idx in 0..size_px {
        let y_px: u32 = (size_px - 1) - row_idx;

        for x_px in 0..size_px {
            let mut sum: [f32; 4] = [0.0; 4];

            for sy in 0..ss {
                let v: f32 = ((y_px as f32) + (((sy as f32) + 0.5) * inv_ss)) * inv_size;
                for sx in 0..ss {
                    let u: f32      = ((x_px as f32) + (((sx as f32) + 0.5) * inv_ss)) * inv_size;
                    let s: [f32; 4] = SampleIconPixel(u, v, aa);
                    for ch in 0..4 { sum[ch] += s[ch]; }
                }
            }

            let avg_a: f32 = (sum[3] * inv_area).clamp(0.0, 1.0);
            let (r, g, b): (u8, u8, u8) = if avg_a > 1.0e-4 {
                let inv_a: f32 = inv_area / avg_a;
                (
                    ((sum[0] * inv_a).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                    ((sum[1] * inv_a).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                    ((sum[2] * inv_a).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                )
            } else {
                (0, 0, 0)
            };
            let a_u8: u8 = (avg_a * 255.0 + 0.5) as u8;

            blob.push(b);
            blob.push(g);
            blob.push(r);
            blob.push(a_u8);

            if a_u8 < 128 {
                let byte_idx: usize = ((row_idx as usize) * and_stride) + ((x_px as usize) / 8);
                and_mask[byte_idx] |= 0x80u8 >> (x_px & 7);
            }
        }
    }

    blob.extend_from_slice(&and_mask);
    blob
}

fn WriteMultiSizeIco(path: &PathBuf) {
    let sizes: [u32; 4] = [16, 32, 48, 256];
    let mut entries: Vec<Vec<u8>> = Vec::with_capacity(sizes.len());
    for idx in 0..sizes.len() {
        entries.push(EncodeIcoDibEntry(sizes[idx]));
    }

    let mut file: File = File::create(path).expect("Failed to create procedural vumeter.ico");
    let _ = file.write_all(&0u16.to_le_bytes());
    let _ = file.write_all(&1u16.to_le_bytes());
    let _ = file.write_all(&(sizes.len() as u16).to_le_bytes());

    let mut offset: u32 = 6 + ((sizes.len() as u32) * 16);
    for idx in 0..sizes.len() {
        let dim_u8: u8  = if sizes[idx] >= 256 { 0 } else { sizes[idx] as u8 };
        let len_u32: u32 = entries[idx].len() as u32;
        let _ = file.write_all(&[dim_u8, dim_u8, 0, 0]);
        let _ = file.write_all(&1u16.to_le_bytes());
        let _ = file.write_all(&32u16.to_le_bytes());
        let _ = file.write_all(&len_u32.to_le_bytes());
        let _ = file.write_all(&offset.to_le_bytes());
        offset += len_u32;
    }

    for idx in 0..entries.len() {
        let _ = file.write_all(&entries[idx]);
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(target_os = "windows")]
    {
        let out_dir:  String  = env::var("OUT_DIR").expect("OUT_DIR not set");
        let ico_path: PathBuf = PathBuf::from(&out_dir).join("vumeter.ico");
        WriteMultiSizeIco(&ico_path);

        if let Some(ico_str) = ico_path.to_str() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon(ico_str);
            res.set("ProductName", "VUMeter");
            res.set("FileDescription", "VUMeter - Zero-RAM Native Rust Studio Audio Meter");
            res.set("LegalCopyright", "Copyright (C) 2026 Francis Mike John Camogao");
            if let Err(err) = res.compile() {
                println!("cargo:warning=Windows resource embedding skipped: {}", err);
            }
        }
    }
}