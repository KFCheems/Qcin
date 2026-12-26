use crate::harness::HarnessKind;
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader};
use std::collections::HashSet;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

pub const KITTY_PREVIEW_IMAGE_ID: u32 = 9042;
pub const KITTY_BANNER_IMAGE_ID: u32 = 9043;
pub const KITTY_WALLPAPER_IMAGE_ID: u32 = 9044;
/// Strictly below all cells with explicit RGB background in Kitty & Ghostty, while visible behind `Color::Reset`.
pub const KITTY_WALLPAPER_Z_INDEX: i32 = -1_073_741_825;
const MAX_PNG_BYTES: u64 = 16 * 1024 * 1024; // 16 MiB safety cap

#[derive(Debug, Clone)]
pub struct MediaCandidate {
    pub path: PathBuf,
    pub name: String,
    pub dimensions: Option<(u32, u32)>,
    pub size_bytes: u64,
    pub modified_at: u64,
    pub source: &'static str,
}

pub type HalfBlockCell = (Option<(u8, u8, u8)>, Option<(u8, u8, u8)>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeAccents {
    pub bg: (u8, u8, u8),
    pub cyan: (u8, u8, u8),
    pub violet: (u8, u8, u8),
    pub pink: (u8, u8, u8),
    pub working: (u8, u8, u8),
}

impl Default for ThemeAccents {
    fn default() -> Self {
        Self {
            bg: (16, 18, 26),
            cyan: (56, 217, 255),
            violet: (186, 130, 255),
            pink: (255, 105, 180),
            working: (74, 242, 161),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalfBlockGrid {
    pub width: u16,
    pub height: u16,
    /// Row-major `width * height` cells: `(top_pixel_rgb, bottom_pixel_rgb)`.
    pub cells: Vec<HalfBlockCell>,
    /// Optional parallel `(top_alpha, bottom_alpha)` (`0..=255`). Empty means opaque (`255`).
    pub alphas: Vec<(u8, u8)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderedBanner {
    None,
    HalfBlock(HalfBlockGrid),
    KittyFile {
        path: PathBuf,
        cols: u16,
        rows: u16,
    },
    KittyPreset {
        spec: String,
        cols: u16,
        rows: u16,
    },
    TextArt(Vec<String>),
}

fn lerp_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t).round().clamp(0.0, 255.0) as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t).round().clamp(0.0, 255.0) as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t).round().clamp(0.0, 255.0) as u8,
    )
}

fn smoothstep01(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bayer4_offset(x: u32, y: u32) -> f32 {
    const M: [[u8; 4]; 4] = [
        [0, 8, 2, 10],
        [12, 4, 14, 6],
        [3, 11, 1, 9],
        [15, 7, 13, 5],
    ];
    let v = M[(y & 3) as usize][(x & 3) as usize] as f32;
    ((v / 16.0) - 0.5) * 2.2
}

/// Fast O(W*H) 3-pass separable box blur (approximates Gaussian diffusion with zero ringing).
fn blur_rgba_box_3pass(img: &image::RgbaImage, rx: u32, ry: u32) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || (rx == 0 && ry == 0) {
        return img.clone();
    }
    let wu = w as usize;
    let hu = h as usize;
    let rxu = rx as usize;
    let ryu = ry as usize;
    let mut cur = img.as_raw().clone();
    let mut tmp = vec![0u8; cur.len()];

    for _ in 0..3 {
        if rxu > 0 && wu > 1 {
            let diam = (rxu * 2 + 1) as u32;
            let half = diam / 2;
            for y in 0..hu {
                let row = y * wu * 4;
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                let mut sa = 0u32;
                for i in -(rxu as isize)..=(rxu as isize) {
                    let sx = i.clamp(0, (wu - 1) as isize) as usize;
                    let idx = row + sx * 4;
                    sr += cur[idx] as u32;
                    sg += cur[idx + 1] as u32;
                    sb += cur[idx + 2] as u32;
                    sa += cur[idx + 3] as u32;
                }
                for x in 0..wu {
                    let dst = row + x * 4;
                    tmp[dst] = ((sr + half) / diam).min(255) as u8;
                    tmp[dst + 1] = ((sg + half) / diam).min(255) as u8;
                    tmp[dst + 2] = ((sb + half) / diam).min(255) as u8;
                    tmp[dst + 3] = ((sa + half) / diam).min(255) as u8;

                    let x_sub = x.saturating_sub(rxu);
                    let x_add = (x + rxu + 1).min(wu - 1);
                    let i_sub = row + x_sub * 4;
                    let i_add = row + x_add * 4;
                    sr = sr + cur[i_add] as u32 - cur[i_sub] as u32;
                    sg = sg + cur[i_add + 1] as u32 - cur[i_sub + 1] as u32;
                    sb = sb + cur[i_add + 2] as u32 - cur[i_sub + 2] as u32;
                    sa = sa + cur[i_add + 3] as u32 - cur[i_sub + 3] as u32;
                }
            }
            std::mem::swap(&mut cur, &mut tmp);
        }

        if ryu > 0 && hu > 1 {
            let diam = (ryu * 2 + 1) as u32;
            let half = diam / 2;
            for x in 0..wu {
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                let mut sa = 0u32;
                for i in -(ryu as isize)..=(ryu as isize) {
                    let sy = i.clamp(0, (hu - 1) as isize) as usize;
                    let idx = (sy * wu + x) * 4;
                    sr += cur[idx] as u32;
                    sg += cur[idx + 1] as u32;
                    sb += cur[idx + 2] as u32;
                    sa += cur[idx + 3] as u32;
                }
                for y in 0..hu {
                    let dst = (y * wu + x) * 4;
                    tmp[dst] = ((sr + half) / diam).min(255) as u8;
                    tmp[dst + 1] = ((sg + half) / diam).min(255) as u8;
                    tmp[dst + 2] = ((sb + half) / diam).min(255) as u8;
                    tmp[dst + 3] = ((sa + half) / diam).min(255) as u8;

                    let y_sub = y.saturating_sub(ryu);
                    let y_add = (y + ryu + 1).min(hu - 1);
                    let i_sub = (y_sub * wu + x) * 4;
                    let i_add = (y_add * wu + x) * 4;
                    sr = sr + cur[i_add] as u32 - cur[i_sub] as u32;
                    sg = sg + cur[i_add + 1] as u32 - cur[i_sub + 1] as u32;
                    sb = sb + cur[i_add + 2] as u32 - cur[i_sub + 2] as u32;
                    sa = sa + cur[i_add + 3] as u32 - cur[i_sub + 3] as u32;
                }
            }
            std::mem::swap(&mut cur, &mut tmp);
        }
    }

    image::RgbaImage::from_raw(w, h, cur).unwrap_or_else(|| img.clone())
}

fn boost_and_blend_rgb_dithered(
    rgb: (u8, u8, u8),
    bg: (u8, u8, u8),
    weight: f32,
    dither: f32,
) -> (u8, u8, u8) {
    let w = weight.clamp(0.0, 1.0);
    let r = rgb.0 as f32;
    let g = rgb.1 as f32;
    let b = rgb.2 as f32;
    let lum = 0.299 * r + 0.587 * g + 0.114 * b;
    let sat = 1.18f32;
    let sr = (lum + (r - lum) * sat).clamp(0.0, 255.0);
    let sg = (lum + (g - lum) * sat).clamp(0.0, 255.0);
    let sb = (lum + (b - lum) * sat).clamp(0.0, 255.0);
    // 10% ambient harmony toward active theme bg so frosted washes fuse seamlessly
    let hr = sr + (bg.0 as f32 - sr) * 0.10;
    let hg = sg + (bg.1 as f32 - sg) * 0.10;
    let hb = sb + (bg.2 as f32 - sb) * 0.10;
    let d = if w > 0.015 { dither } else { 0.0 };
    let out_r = (bg.0 as f32 + (hr - bg.0 as f32) * w + d)
        .round()
        .clamp(0.0, 255.0) as u8;
    let out_g = (bg.1 as f32 + (hg - bg.1 as f32) * w + d)
        .round()
        .clamp(0.0, 255.0) as u8;
    let out_b = (bg.2 as f32 + (hb - bg.2 as f32) * w + d)
        .round()
        .clamp(0.0, 255.0) as u8;
    (out_r, out_g, out_b)
}

/// Gentle 3x3 unsharp mask preserving alpha so downsampled 4K art stays razor sharp.
fn apply_micro_contrast(img: &image::RgbaImage, strength: f32) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    if w < 3 || h < 3 || strength <= 0.0 {
        return img.clone();
    }
    let s = strength.clamp(0.0, 0.8);
    image::RgbaImage::from_fn(w, h, |x, y| {
        let c = img.get_pixel(x, y);
        if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
            return *c;
        }
        let mut sr = 0i32;
        let mut sg = 0i32;
        let mut sb = 0i32;
        let n = [
            img.get_pixel(x - 1, y),
            img.get_pixel(x + 1, y),
            img.get_pixel(x, y - 1),
            img.get_pixel(x, y + 1),
        ];
        for p in n {
            sr += p[0] as i32;
            sg += p[1] as i32;
            sb += p[2] as i32;
        }
        let ar = sr as f32 * 0.25;
        let ag = sg as f32 * 0.25;
        let ab = sb as f32 * 0.25;
        image::Rgba([
            (c[0] as f32 + (c[0] as f32 - ar) * s).round().clamp(0.0, 255.0) as u8,
            (c[1] as f32 + (c[1] as f32 - ag) * s).round().clamp(0.0, 255.0) as u8,
            (c[2] as f32 + (c[2] as f32 - ab) * s).round().clamp(0.0, 255.0) as u8,
            c[3],
        ])
    })
}

/// Smooth superellipse (`|nx|^4 + |ny|^4`) feather mask giving custom banners floating
/// rounded-edge integration with zero harsh rectangular boundaries.
fn squircle_mask_alpha(x: u32, y: u32, w: u32, h: u32) -> f32 {
    let nx = if w > 1 {
        (x as f32 / (w - 1) as f32) * 2.0 - 1.0
    } else {
        0.0
    };
    let ny = if h > 1 {
        (y as f32 / (h - 1) as f32) * 2.0 - 1.0
    } else {
        0.0
    };
    let d = nx.abs().powi(4) + ny.abs().powi(4);
    if d <= 0.60 {
        1.0
    } else if d >= 1.04 {
        0.0
    } else {
        1.0 - smoothstep01((d - 0.60) / (1.04 - 0.60))
    }
}

/// Deep 20% 4-edge melt into theme bg plus gentle Focus-Halo softening behind the
/// central Draft composer box so both artwork and input stay crisp and legible.
fn focus_halo_factor(col: u32, row: u32, w: u32, h: u32) -> f32 {
    let u = if w > 1 { col as f32 / (w - 1) as f32 } else { 0.5 };
    let v = if h > 1 { row as f32 / (h - 1) as f32 } else { 0.5 };
    let edge_x = smoothstep01(u / 0.20) * smoothstep01((1.0 - u) / 0.20);
    let edge_y = smoothstep01(v / 0.20) * smoothstep01((1.0 - v) / 0.20);
    let edge = edge_x * edge_y;
    let dx = (u - 0.50) / 0.34;
    let dy = (v - 0.58) / 0.24;
    let halo = 1.0 - 0.26 * (-(dx * dx + dy * dy)).exp();
    edge * halo
}

fn rgba_to_alpha_halfblock(img: &image::RgbaImage) -> HalfBlockGrid {
    let w = img.width() as u16;
    let h_px = img.height();
    let grid_h = h_px.div_ceil(2) as u16;
    let cap = (w as usize) * (grid_h as usize);
    let mut cells = Vec::with_capacity(cap);
    let mut alphas = Vec::with_capacity(cap);
    for gr in 0..grid_h {
        let ty = (gr as u32) * 2;
        let by = ty + 1;
        for gc in 0..w {
            let tp = img.get_pixel(gc as u32, ty);
            let (top, ta) = if tp[3] >= 10 {
                (Some((tp[0], tp[1], tp[2])), tp[3])
            } else {
                (None, 0)
            };
            let (bot, ba) = if by < h_px {
                let bp = img.get_pixel(gc as u32, by);
                if bp[3] >= 10 {
                    (Some((bp[0], bp[1], bp[2])), bp[3])
                } else {
                    (None, 0)
                }
            } else {
                (None, 0)
            };
            cells.push((top, bot));
            alphas.push((ta, ba));
        }
    }
    HalfBlockGrid {
        width: w,
        height: grid_h,
        cells,
        alphas,
    }
}

fn fast_two_stage_resize<I: image::GenericImageView<Pixel = image::Rgba<u8>>>(
    img: &I,
    tw: u32,
    th: u32,
) -> image::RgbaImage {
    let (sw, sh) = img.dimensions();
    if sw > tw.saturating_mul(3) && sh > th.saturating_mul(3) {
        let mid = image::imageops::resize(
            img,
            tw.saturating_mul(2).max(1),
            th.saturating_mul(2).max(1),
            FilterType::Triangle,
        );
        image::imageops::resize(&mid, tw.max(1), th.max(1), FilterType::Lanczos3)
    } else {
        image::imageops::resize(img, tw.max(1), th.max(1), FilterType::Lanczos3)
    }
}

fn blend_wallpaper_rgba_to_halfblock(
    img: &image::RgbaImage,
    cols: u16,
    rows: u16,
    opacity: u8,
    bg_rgb: (u8, u8, u8),
) -> HalfBlockGrid {
    let norm = (opacity.clamp(15, 100) as f32) / 100.0;
    // Ease-in frosted-glass curve: 55% -> ~0.26, 75% -> ~0.39, 100% -> 0.58 (strictly monotonic)
    let alpha_base = norm.powf(1.35) * 0.58;
    let iw = img.width().max(1);
    let ih = img.height().max(1);
    let sample = |px: u32, py: u32| -> Option<(u8, u8, u8)> {
        let p = img.get_pixel(px.min(iw - 1), py.min(ih - 1));
        if p[3] < 24 {
            return None;
        }
        let fade = focus_halo_factor(px, py, iw, ih);
        let w = (p[3] as f32 / 255.0) * alpha_base * fade;
        let rgb = boost_and_blend_rgb_dithered((p[0], p[1], p[2]), bg_rgb, w, bayer4_offset(px, py));
        let dist = (rgb.0 as i32 - bg_rgb.0 as i32).abs()
            + (rgb.1 as i32 - bg_rgb.1 as i32).abs()
            + (rgb.2 as i32 - bg_rgb.2 as i32).abs();
        (dist >= 3).then_some(rgb)
    };

    let mut cells = Vec::with_capacity((cols as usize) * (rows as usize));
    for r in 0..rows {
        let ty = (r as u32) * 2;
        let by = ty + 1;
        for c in 0..cols {
            let px = c as u32;
            let top = sample(px, ty);
            let bot = if by < ih { sample(px, by) } else { None };
            cells.push((top, bot));
        }
    }

    HalfBlockGrid {
        width: cols,
        height: rows,
        cells,
        alphas: Vec::new(),
    }
}

fn generate_preset_wallpaper_rgba(
    preset: &str,
    w: u32,
    h: u32,
    theme: ThemeAccents,
) -> Option<image::RgbaImage> {
    let w = w.max(1);
    let h = h.max(1);
    let wf = w as f32;
    let hf = h as f32;
    match preset.trim().to_ascii_lowercase().as_str() {
        "preset:aurora" => Some(image::RgbaImage::from_fn(w, h, |x, y| {
            let u = x as f32 / wf;
            let v = y as f32 / hf;
            let ridge_far =
                0.62 - 0.08 * (u * 5.2 + 0.5).sin().abs() - 0.03 * (u * 13.7 + 1.1).cos();
            let ridge_near =
                0.69 - 0.05 * (u * 8.4 + 2.3).sin().abs() - 0.025 * (u * 19.3).sin();
            let horizon = 0.72f32;
            let star_hash = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
            let star_hash = (star_hash ^ (star_hash >> 13)).wrapping_mul(1_274_126_177);
            let star = if v < ridge_far && (star_hash & 0x7f) == 0 {
                0.92
            } else if v < ridge_far && (star_hash & 0x3f) == 1 {
                0.42
            } else {
                0.0
            };
            let curtain = |uu: f32, vv: f32| -> (f32, f32, f32, f32) {
                let fold1 = 0.28 + 0.09 * (uu * 5.5 + 0.4).sin() + 0.04 * (uu * 12.0).cos();
                let fold2 = 0.36 + 0.11 * (uu * 4.2 + 2.1).cos() + 0.05 * (uu * 9.8 + 0.7).sin();
                let rays = ((uu * 46.0 + (vv * 3.0).sin() * 2.2).sin() * 0.5 + 0.5).powf(2.1);
                let b1 = (-((vv - fold1) * 5.8).powi(2)).exp() * (0.45 + 0.55 * rays);
                let b2 = (-((vv - fold2) * 5.0).powi(2)).exp() * (0.4 + 0.6 * rays);
                let mix1 = lerp_rgb(theme.working, theme.cyan, (uu * 1.15).clamp(0.0, 1.0));
                let mix2 = lerp_rgb(theme.cyan, theme.violet, (uu * 1.4 - 0.15).clamp(0.0, 1.0));
                let cr = mix1.0 as f32 * b1 + mix2.0 as f32 * b2 * 0.85;
                let cg = mix1.1 as f32 * b1 + mix2.1 as f32 * b2 * 0.85;
                let cb = mix1.2 as f32 * b1 + mix2.2 as f32 * b2 * 0.85;
                let a = (b1 * 0.78 + b2 * 0.62).clamp(0.0, 1.0);
                (cr, cg, cb, a)
            };
            if v >= horizon {
                // Rippled lake reflection of aurora curtains
                let rv = (horizon - (v - horizon) * 1.25).clamp(0.05, horizon);
                let ripple = (v * 90.0 + (u * 20.0).sin() * 1.5).sin() * 0.012;
                let (cr, cg, cb, a) = curtain((u + ripple).clamp(0.0, 1.0), rv);
                let fade = (1.0 - (v - horizon) / 0.35).clamp(0.25, 1.0);
                image::Rgba([
                    (cr * 0.68 * fade).clamp(0.0, 255.0) as u8,
                    (cg * 0.72 * fade).clamp(0.0, 255.0) as u8,
                    (cb * 0.80 * fade).clamp(0.0, 255.0) as u8,
                    (a * 0.72 * fade * 255.0).clamp(0.0, 255.0) as u8,
                ])
            } else if v >= ridge_near {
                // Dark foreground silhouette
                image::Rgba([theme.bg.0, theme.bg.1, theme.bg.2, 220])
            } else if v >= ridge_far {
                // Misty mid-range mountain silhouette tinted subtly by aurora
                let ridge_c = lerp_rgb(theme.bg, theme.violet, 0.24);
                image::Rgba([ridge_c.0, ridge_c.1, ridge_c.2, 185])
            } else {
                let (cr, cg, cb, a) = curtain(u, v);
                let sr = (cr + star * 240.0).clamp(0.0, 255.0) as u8;
                let sg = (cg + star * 248.0).clamp(0.0, 255.0) as u8;
                let sb = (cb + star * 255.0).clamp(0.0, 255.0) as u8;
                let sa = (a + star).clamp(0.0, 1.0);
                image::Rgba([sr, sg, sb, (sa * 255.0) as u8])
            }
        })),
        "preset:nebula" => Some(image::RgbaImage::from_fn(w, h, |x, y| {
            let nx = (x as f32 / wf) * 2.0 - 1.0;
            let ny = (y as f32 / hf) * 2.0 - 1.0;
            let warp_x = nx + 0.14 * (ny * 3.8).sin();
            let warp_y = ny + 0.14 * (nx * 3.4).cos();
            let r = (warp_x * warp_x + warp_y * warp_y).sqrt();
            let theta = warp_y.atan2(warp_x);
            let arm1 = ((theta * 2.0 - r * 7.6).cos() * 0.5 + 0.5).powf(2.4);
            let arm2 = ((theta * 2.0 - r * 7.6 + std::f32::consts::PI).cos() * 0.5 + 0.5)
                .powf(2.6);
            let core = (-r * r * 4.2).exp();
            let ring = (-((r - 0.55).powi(2)) * 34.0).exp();
            let hash = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
            let hash = (hash ^ (hash >> 13)).wrapping_mul(1_274_126_177);
            let star = if (hash & 0x7f) == 0 {
                0.98
            } else if (hash & 0x3f) == 1 {
                0.48
            } else {
                0.0
            };
            let falloff = (1.0 - r * 0.68).clamp(0.0, 1.0);
            let cr = (arm1 * theme.cyan.0 as f32
                + arm2 * theme.pink.0 as f32
                + ring * theme.violet.0 as f32
                + core * 225.0)
                * falloff
                + star * 245.0;
            let cg = (arm1 * theme.cyan.1 as f32
                + arm2 * theme.pink.1 as f32
                + ring * theme.violet.1 as f32
                + core * 235.0)
                * falloff
                + star * 248.0;
            let cb = (arm1 * theme.cyan.2 as f32
                + arm2 * theme.pink.2 as f32
                + ring * theme.violet.2 as f32
                + core * 255.0)
                * falloff
                + star * 255.0;
            let intensity =
                ((arm1 * 0.58 + arm2 * 0.52 + ring * 0.48 + core * 0.72) * falloff + star)
                    .clamp(0.0, 1.0);
            image::Rgba([
                cr.clamp(0.0, 255.0) as u8,
                cg.clamp(0.0, 255.0) as u8,
                cb.clamp(0.0, 255.0) as u8,
                (intensity * 255.0) as u8,
            ])
        })),
        "preset:sunset" => Some(image::RgbaImage::from_fn(w, h, |x, y| {
            let u = x as f32 / wf;
            let v = y as f32 / hf;
            let horizon = 0.58f32;
            if v < horizon {
                // Retro synthwave sun + glowing sky band
                let sx = (u - 0.5) * 1.9;
                let sy = (v - 0.44) * 1.0;
                let sr = (sx * sx + sy * sy).sqrt();
                let sun_mask = sr < 0.27;
                let scan_gap = v > 0.40 && (((v - 0.40) * 58.0).fract() > 0.58);
                let sky_glow = (-((v - horizon) * 4.2).powi(2)).exp();
                let sun_halo = (-sr * sr * 9.0).exp() * 0.65;
                if sun_mask && !scan_gap {
                    let t = ((v - 0.17) / 0.41).clamp(0.0, 1.0);
                    let sc = lerp_rgb((255, 224, 96), theme.pink, t);
                    image::Rgba([sc.0, sc.1, sc.2, 245])
                } else {
                    let cr = theme.pink.0 as f32 * sky_glow * 0.55
                        + theme.violet.0 as f32 * (0.18 + sun_halo * 0.6)
                        + 255.0 * sun_halo * 0.35;
                    let cg = theme.pink.1 as f32 * sky_glow * 0.35
                        + theme.violet.1 as f32 * (0.16 + sun_halo * 0.4)
                        + 170.0 * sun_halo * 0.25;
                    let cb = theme.violet.2 as f32 * (0.45 + sky_glow * 0.4)
                        + theme.cyan.2 as f32 * sun_halo * 0.25;
                    let a = (sky_glow * 0.72 + sun_halo * 0.65).clamp(0.0, 1.0);
                    image::Rgba([
                        cr.clamp(0.0, 255.0) as u8,
                        cg.clamp(0.0, 255.0) as u8,
                        cb.clamp(0.0, 255.0) as u8,
                        (a * 255.0) as u8,
                    ])
                }
            } else {
                // Perspective neon grid receding toward the horizon
                let depth = ((v - horizon) / (1.0 - horizon)).max(0.015);
                let persp_x = (u - 0.5) / depth;
                let gx = (persp_x * 2.8).fract().abs();
                let gz = (1.1 / depth).fract();
                let line_x = (gx < 0.08 || gx > 0.92) as u8 as f32;
                let line_z = (gz < 0.14 || gz > 0.86) as u8 as f32;
                let grid = (line_x + line_z).clamp(0.0, 1.0);
                let h_edge = (-(v - horizon).abs() * 34.0).exp();
                let c = lerp_rgb(theme.violet, theme.cyan, depth.clamp(0.0, 1.0));
                let r = c.0 as f32 * (grid * 0.85 + 0.12) + theme.pink.0 as f32 * h_edge * 0.85;
                let g = c.1 as f32 * (grid * 0.85 + 0.10) + theme.pink.1 as f32 * h_edge * 0.65;
                let b = c.2 as f32 * (grid * 0.95 + 0.16) + theme.cyan.2 as f32 * h_edge * 0.55;
                let a = (grid * (0.35 + 0.55 * depth) + h_edge * 0.8 + 0.12).clamp(0.0, 1.0);
                image::Rgba([
                    r.clamp(0.0, 255.0) as u8,
                    g.clamp(0.0, 255.0) as u8,
                    b.clamp(0.0, 255.0) as u8,
                    (a * 255.0) as u8,
                ])
            }
        })),
        "preset:sakura" => Some(image::RgbaImage::from_fn(w, h, |x, y| {
            let u = x as f32 / wf;
            let v = y as f32 / hf;
            // Moon halo in upper right
            let mdx = (u - 0.78) * 1.6;
            let mdy = v - 0.24;
            let md = (mdx * mdx + mdy * mdy).sqrt();
            let moon = if md < 0.12 { 1.0 } else { 0.0 };
            let moon_halo = (-md * md * 14.0).exp() * 0.55;
            let wind = ((u * 5.8 - v * 4.2).sin() * 0.5 + 0.5).powf(2.4);
            let wind2 = ((u * 9.5 - v * 6.5 + 1.7).cos() * 0.5 + 0.5).powf(3.0);
            let mut petal = 0.0f32;
            let mut ice = 0.0f32;
            for i in 0..22u32 {
                let fi = i as f32;
                let px = ((fi * 0.618_034 + 0.11) % 1.0) * 0.94 + 0.03;
                let py = ((fi * 0.381_966 + 0.19) % 1.0) * 0.90 + 0.05;
                let dx = u - px;
                let dy = v - py;
                let rad = 0.026 + (i % 4) as f32 * 0.011;
                let d = (-(dx * dx + dy * dy) / (rad * rad)).exp();
                if i % 3 == 0 {
                    ice += d * 0.85;
                } else {
                    petal += d;
                }
            }
            let r = wind * 255.0 * 0.52 + wind2 * 212.0 * 0.42 + petal * 255.0 + ice * 148.0 + moon * 255.0 + moon_halo * 240.0;
            let g = wind * 148.0 * 0.52 + wind2 * 168.0 * 0.42 + petal * 150.0 + ice * 224.0 + moon * 244.0 + moon_halo * 216.0;
            let b = wind * 198.0 * 0.52 + wind2 * 247.0 * 0.42 + petal * 204.0 + ice * 255.0 + moon * 238.0 + moon_halo * 232.0;
            let a = (wind * 0.34 + wind2 * 0.28 + petal * 0.82 + ice * 0.66 + moon * 0.95 + moon_halo * 0.6).clamp(0.0, 1.0);
            image::Rgba([
                r.clamp(0.0, 255.0) as u8,
                g.clamp(0.0, 255.0) as u8,
                b.clamp(0.0, 255.0) as u8,
                (a * 255.0) as u8,
            ])
        })),
        "preset:topo" | "preset:wave" => Some(image::RgbaImage::from_fn(w, h, |x, y| {
            let u = x as f32 / wf;
            let v = y as f32 / hf;
            // Multi-octave topographic elevation contour field tinted by active theme
            let elev = 0.5
                + 0.24 * (u * 5.2 + (v * 3.1).sin()).sin()
                + 0.19 * (v * 6.4 - (u * 2.8).cos()).cos()
                + 0.11 * ((u + v) * 9.5).sin();
            let band = (elev * 10.0).fract();
            let line = (-((band - 0.5).abs() * 14.0).powi(2)).exp();
            let major = if ((elev * 5.0).fract() - 0.5).abs() < 0.08 {
                0.35
            } else {
                0.0
            };
            let grad = lerp_rgb(
                lerp_rgb(theme.cyan, theme.violet, u.clamp(0.0, 1.0)),
                theme.pink,
                (v * 0.75).clamp(0.0, 1.0),
            );
            let intensity = (line * 0.82 + major + elev * 0.14).clamp(0.0, 1.0);
            image::Rgba([grad.0, grad.1, grad.2, (intensity * 240.0) as u8])
        })),
        _ => None,
    }
}

/// Decode a PNG / JPEG / BMP image into a sharp, terminal-blended TrueColor half-block (`▀`)
/// wallpaper using Lanczos3 resampling, micro-contrast clarity, and Focus-Halo depth-of-field.
pub fn decode_image_to_wallpaper(
    path: &Path,
    cols: u16,
    rows: u16,
    opacity: u8,
    bg_rgb: (u8, u8, u8),
) -> Result<HalfBlockGrid, String> {
    if cols == 0 || rows == 0 {
        return Err("画布尺寸无效".to_string());
    }
    let meta = fs::metadata(path).map_err(|e| format!("读取壁纸失败: {e}"))?;
    if meta.len() > MAX_PNG_BYTES {
        return Err("壁纸超过 16 MB 限制".to_string());
    }
    let reader = ImageReader::open(path)
        .map_err(|e| format!("打开壁纸失败: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("识别壁纸格式失败: {e}"))?;
    let rgba = reader
        .decode()
        .map_err(|e| format!("解码壁纸失败: {e}"))?
        .to_rgba8();
    let (sw, sh) = rgba.dimensions();
    if sw == 0 || sh == 0 {
        return Err("壁纸尺寸无效".to_string());
    }

    let target_aspect = (cols as f64) / ((rows as f64) * 2.0);
    let src_aspect = (sw as f64) / (sh as f64);
    let tw = (cols as u32).max(1);
    let th = ((rows as u32) * 2).max(1);
    let resized = if src_aspect > target_aspect {
        let cw = ((sh as f64 * target_aspect).round() as u32).clamp(1, sw);
        let cx = (sw - cw) / 2;
        let sub = image::imageops::crop_imm(&rgba, cx, 0, cw, sh);
        fast_two_stage_resize(&*sub, tw, th)
    } else {
        let ch = ((sw as f64 / target_aspect).round() as u32).clamp(1, sh);
        let cy = (sh - ch) / 2;
        let sub = image::imageops::crop_imm(&rgba, 0, cy, sw, ch);
        fast_two_stage_resize(&*sub, tw, th)
    };
    let rx = ((tw as f32 * 0.055).round() as u32).clamp(2, 8);
    let ry = ((th as f32 * 0.055).round() as u32).clamp(2, 8);
    let frosted = blur_rgba_box_3pass(&resized, rx, ry);
    Ok(blend_wallpaper_rgba_to_halfblock(&frosted, cols, rows, opacity, bg_rgb))
}

/// Load a DIY wallpaper (preset name or PNG/JPG/BMP path) blended softly into the terminal.
pub fn load_wallpaper(
    spec: &str,
    cols: u16,
    rows: u16,
    opacity: u8,
    theme: ThemeAccents,
) -> Option<HalfBlockGrid> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || cols < 8 || rows < 4 {
        return None;
    }
    let tw = cols as u32;
    let th = (rows as u32) * 2;
    if let Some(rgba) = generate_preset_wallpaper_rgba(trimmed, tw, th, theme) {
        return Some(blend_wallpaper_rgba_to_halfblock(&rgba, cols, rows, opacity, theme.bg));
    }
    let path = crate::config::expand_tilde(trimmed);
    if !path.is_file() || !is_decodable_image_path(&path) {
        return None;
    }
    decode_image_to_wallpaper(&path, cols, rows, opacity, theme.bg).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImagePickerTarget {
    Banner,
    Wallpaper,
}

fn parse_picker_stdout(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    path.is_file().then_some(path)
}

#[cfg(target_os = "linux")]
fn pick_image_file_dialog(title: &str, start_dir: Option<&Path>) -> Result<Option<PathBuf>, String> {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Err("当前为无桌面终端（未检测到 DISPLAY/WAYLAND），请直接输入图片路径或使用 Alt+V 预览选图".to_string());
    }
    let is_kde = std::env::var("XDG_CURRENT_DESKTOP")
        .map(|s| s.to_ascii_lowercase().contains("kde"))
        .unwrap_or(false);
    let backends: &[&str] = if is_kde {
        &["kdialog", "zenity", "yad", "python3"]
    } else {
        &["zenity", "kdialog", "yad", "python3"]
    };

    for backend in backends {
        let mut cmd = Command::new(backend);
        match *backend {
            "zenity" => {
                cmd.args([
                    "--file-selection",
                    "--title",
                    title,
                    "--file-filter=图片文件 (*.png *.jpg *.jpeg *.bmp) | *.png *.PNG *.jpg *.JPG *.jpeg *.JPEG *.bmp *.BMP",
                    "--file-filter=所有文件 | *",
                ]);
                if let Some(dir) = start_dir {
                    let s = dir.to_string_lossy();
                    cmd.arg(format!("--filename={}/", s.trim_end_matches('/')));
                }
            }
            "kdialog" => {
                let dir_arg = start_dir
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| ".".to_string());
                cmd.args([
                    "--getopenfilename",
                    &dir_arg,
                    "图片文件 (*.png *.jpg *.jpeg *.bmp);;所有文件 (*)",
                    "--title",
                    title,
                ]);
            }
            "yad" => {
                cmd.args([
                    "--file",
                    "--title",
                    title,
                    "--file-filter=Images | *.png *.jpg *.jpeg *.bmp",
                ]);
                if let Some(dir) = start_dir {
                    let s = dir.to_string_lossy();
                    cmd.arg(format!("--filename={}/", s.trim_end_matches('/')));
                }
            }
            "python3" => {
                let py = "import os, tkinter as tk; from tkinter import filedialog; \
                          r = tk.Tk(); r.withdraw(); r.attributes('-topmost', True); \
                          kw = {'title': os.environ.get('QCIN_PICK_TITLE', '选择图片'), \
                                'filetypes': [('Images', '*.png *.jpg *.jpeg *.bmp'), ('All files', '*.*')]}; \
                          d = os.environ.get('QCIN_PICK_DIR', ''); \
                          kw.update({'initialdir': d} if d else {}); \
                          print(filedialog.askopenfilename(**kw) or ''); r.destroy()";
                cmd.args(["-c", py])
                    .env("QCIN_PICK_TITLE", title)
                    .env(
                        "QCIN_PICK_DIR",
                        start_dir
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_default(),
                    );
            }
            _ => continue,
        }
        match cmd.stdin(Stdio::null()).output() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("启动文件选择器失败: {e}")),
            Ok(out) => {
                if !out.status.success() {
                    return Ok(None);
                }
                let text = String::from_utf8_lossy(&out.stdout);
                return Ok(parse_picker_stdout(&text));
            }
        }
    }
    Err("未找到系统文件选择器（请安装 zenity 或 kdialog）".to_string())
}

#[cfg(target_os = "macos")]
fn pick_image_file_dialog(title: &str, start_dir: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let script = if start_dir.is_some() {
        r#"on run argv
try
    set initDir to POSIX file (item 2 of argv) as alias
    set f to choose file with prompt (item 1 of argv) default location initDir of type {"png", "jpg", "jpeg", "bmp", "public.image"}
    return POSIX path of f
on error
    return ""
end try
end run"#
    } else {
        r#"on run argv
try
    set f to choose file with prompt (item 1 of argv) of type {"png", "jpg", "jpeg", "bmp", "public.image"}
    return POSIX path of f
on error
    return ""
end try
end run"#
    };
    let mut cmd = Command::new("osascript");
    cmd.args(["-e", script, "--", title]);
    if let Some(dir) = start_dir {
        cmd.arg(dir.to_string_lossy().as_ref());
    }
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("启动访达选图失败: {e}"))?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(parse_picker_stdout(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(windows)]
fn pick_image_file_dialog(title: &str, start_dir: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let title_esc = title.replace('\'', "''");
    let init_line = start_dir
        .map(|p| {
            let s = p.to_string_lossy().replace('\'', "''");
            format!("$d.InitialDirectory = '{s}'; ")
        })
        .unwrap_or_default();
    let ps = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.OpenFileDialog; \
         $d.Title = '{title_esc}'; \
         $d.Filter = 'Images (*.png;*.jpg;*.jpeg;*.bmp)|*.png;*.jpg;*.jpeg;*.bmp|All files (*.*)|*.*'; \
         {init_line}\
         if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.FileName }}"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &ps])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("启动文件选择器失败: {e}"))?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(parse_picker_stdout(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn pick_image_file_dialog(_title: &str, _start_dir: Option<&Path>) -> Result<Option<PathBuf>, String> {
    Err("当前平台暂不支持系统文件对话框".to_string())
}

/// Spawn a non-blocking OS native file picker dialog for selecting a Wallpaper or Banner image.
pub fn spawn_system_image_picker(
    target: ImagePickerTarget,
    initial_dir: Option<PathBuf>,
) -> Receiver<Result<Option<PathBuf>, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let title = match target {
            ImagePickerTarget::Wallpaper => "选择 Qcin 背景壁纸图片",
            ImagePickerTarget::Banner => "选择 Qcin 启动图",
        };
        let start_dir = initial_dir
            .filter(|p| p.is_dir())
            .or_else(|| dirs::picture_dir().filter(|p| p.is_dir()))
            .or_else(dirs::home_dir);
        let res = pick_image_file_dialog(title, start_dir.as_deref());
        let _ = tx.send(res);
    });
    rx
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftAttachment {
    pub path: PathBuf,
    pub name: String,
    pub is_image: bool,
    pub size_bytes: u64,
    pub dimensions: Option<(u32, u32)>,
    pub from_clipboard: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardContent {
    Image(PathBuf),
    Files(Vec<PathBuf>),
    Text(String),
    Empty,
}

pub fn is_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp"
    )
}

fn is_decodable_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "bmp"
    )
}

/// Detect whether the outer terminal supports the Kitty Graphics Protocol.
pub fn supports_kitty_graphics() -> bool {
    if std::env::var_os("KITTY_WINDOW_ID").is_some()
        || std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some()
        || std::env::var_os("WEZTERM_EXECUTABLE").is_some()
        || std::env::var_os("KONSOLE_VERSION").is_some()
    {
        return true;
    }
    let term = std::env::var("TERM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let prog = std::env::var("TERM_PROGRAM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    term.contains("kitty")
        || term.contains("ghostty")
        || term.contains("wezterm")
        || prog.contains("ghostty")
        || prog.contains("wezterm")
        || prog.contains("kitty")
}

/// Detect whether the outer terminal supports spec-conformant negative z-index Kitty wallpaper layering.
/// Strictly limited to Kitty & Ghostty outside tmux/screen so we never paint over text cells.
pub fn supports_kitty_wallpaper() -> bool {
    if std::env::var_os("TMUX").is_some() || std::env::var_os("STY").is_some() {
        return false;
    }
    if std::env::var_os("KITTY_WINDOW_ID").is_some()
        || std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some()
    {
        return true;
    }
    let term = std::env::var("TERM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let prog = std::env::var("TERM_PROGRAM")
        .unwrap_or_default()
        .to_ascii_lowercase();
    term.contains("kitty")
        || term.contains("ghostty")
        || prog.contains("kitty")
        || prog.contains("ghostty")
}

/// Parse `(width, height)` from a valid PNG header (24-byte signature + IHDR).
pub fn parse_png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes.len() < 24 || bytes[0..8] != PNG_SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

fn read_png_dimensions_from_file(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut hdr = [0u8; 24];
    f.read_exact(&mut hdr).ok()?;
    parse_png_dimensions(&hdr)
}

fn read_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    read_png_dimensions_from_file(path).or_else(|| image::image_dimensions(path).ok())
}

pub fn fit_kitty_dims(img_w: u32, img_h: u32, max_cols: u16, max_rows: u16) -> (u16, u16) {
    let mc = max_cols.max(2) as f64;
    let mr = max_rows.max(1) as f64;
    if img_w == 0 || img_h == 0 {
        return (max_cols.max(2), max_rows.max(1));
    }
    // Terminal character cells are roughly 1:2 (twice as tall as wide).
    let aspect_in_cells = (img_w as f64) / ((img_h as f64) / 2.0);
    let mut cols = mr * aspect_in_cells;
    let mut rows = mr;
    if cols > mc {
        cols = mc;
        rows = mc / aspect_in_cells;
    }
    (
        (cols.round() as u16).clamp(2, max_cols.max(2)),
        (rows.round() as u16).clamp(1, max_rows.max(1)),
    )
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Build chunked Kitty Graphics APC sequence (`f=100` native PNG) sized to `(cols, rows)` with optional `z` layer.
pub fn build_kitty_png_sequence_z(
    png_bytes: &[u8],
    image_id: u32,
    cols: u16,
    rows: u16,
    z_index: Option<i32>,
) -> String {
    let encoded = base64_encode(png_bytes);
    let bytes = encoded.as_bytes();
    let chunk_size = 4096usize;
    let mut out = String::with_capacity(bytes.len() + 256);

    if bytes.is_empty() {
        return out;
    }

    let z_part = z_index.map(|z| format!("z={z},")).unwrap_or_default();
    let total_chunks = bytes.len().div_ceil(chunk_size);
    for (idx, chunk) in bytes.chunks(chunk_size).enumerate() {
        let more = if idx + 1 < total_chunks { 1 } else { 0 };
        let payload = std::str::from_utf8(chunk).unwrap_or("");
        if idx == 0 {
            out.push_str(&format!(
                "\x1b_Ga=T,f=100,i={image_id},c={cols},r={rows},C=1,{z_part}q=2,m={more};{payload}\x1b\\"
            ));
        } else {
            out.push_str(&format!("\x1b_Gm={more};{payload}\x1b\\"));
        }
    }
    out
}

/// Build chunked Kitty Graphics APC sequence (`f=100` native PNG) sized to `(cols, rows)`.
pub fn build_kitty_png_sequence(png_bytes: &[u8], image_id: u32, cols: u16, rows: u16) -> String {
    build_kitty_png_sequence_z(png_bytes, image_id, cols, rows, None)
}

/// Build Kitty Graphics APC sequence to remove a previously displayed inline image.
pub fn build_kitty_delete_sequence(image_id: u32) -> String {
    format!("\x1b_Ga=d,d=i,i={image_id},q=2;\x1b\\")
}

/// Load a PNG file and generate its Kitty Graphics transmission sequence.
#[cfg(test)]
pub fn load_kitty_png_sequence(
    path: &Path,
    image_id: u32,
    cols: u16,
    rows: u16,
) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("读取图片失败: {e}"))?;
    if meta.len() > MAX_PNG_BYTES {
        return Err("图片超过 16 MB 限制".to_string());
    }
    let bytes = fs::read(path).map_err(|e| format!("读取图片失败: {e}"))?;
    if parse_png_dimensions(&bytes).is_none() {
        return Err("不是有效的 PNG 图片".to_string());
    }
    Ok(build_kitty_png_sequence(&bytes, image_id, cols.max(4), rows.max(2)))
}

/// Load a PNG / JPEG / BMP file and generate a properly aspect-fitted Kitty Graphics sequence.
pub fn load_kitty_image_sequence(
    path: &Path,
    image_id: u32,
    cols: u16,
    rows: u16,
) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("读取图片失败: {e}"))?;
    if meta.len() > MAX_PNG_BYTES {
        return Err("图片超过 16 MB 限制".to_string());
    }
    let raw = fs::read(path).map_err(|e| format!("读取图片失败: {e}"))?;
    if let Some((w, h)) = parse_png_dimensions(&raw) {
        let (fc, fr) = fit_kitty_dims(w, h, cols.max(4), rows.max(2));
        return Ok(build_kitty_png_sequence(&raw, image_id, fc, fr));
    }
    let dyn_img = ImageReader::new(Cursor::new(&raw))
        .with_guessed_format()
        .map_err(|e| format!("识别图片格式失败: {e}"))?
        .decode()
        .map_err(|e| format!("解码图片失败: {e}"))?;
    let (fc, fr) = fit_kitty_dims(dyn_img.width(), dyn_img.height(), cols.max(4), rows.max(2));
    let mut png_buf: Vec<u8> = Vec::new();
    dyn_img
        .write_to(&mut Cursor::new(&mut png_buf), ImageFormat::Png)
        .map_err(|e| format!("编码 PNG 失败: {e}"))?;
    Ok(build_kitty_png_sequence(&png_buf, image_id, fc, fr))
}

/// Load a PNG / JPEG / BMP file and generate a squircle-feathered Kitty Graphics banner
/// so custom start-screen images float cleanly with soft transparent rounded corners.
pub fn load_kitty_banner_sequence(
    path: &Path,
    image_id: u32,
    cols: u16,
    rows: u16,
) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("读取启动图失败: {e}"))?;
    if meta.len() > MAX_PNG_BYTES {
        return Err("启动图超过 16 MB 限制".to_string());
    }
    let mut rgba = ImageReader::open(path)
        .map_err(|e| format!("打开启动图失败: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("识别启动图格式失败: {e}"))?
        .decode()
        .map_err(|e| format!("解码启动图失败: {e}"))?
        .to_rgba8();
    let (sw, sh) = rgba.dimensions();
    if sw == 0 || sh == 0 {
        return Err("启动图尺寸无效".to_string());
    }
    let max_dim = 512u32;
    if sw > max_dim || sh > max_dim {
        let scale = (max_dim as f64) / (sw.max(sh) as f64);
        let tw = ((sw as f64 * scale).round() as u32).max(1);
        let th = ((sh as f64 * scale).round() as u32).max(1);
        rgba = fast_two_stage_resize(&rgba, tw, th);
    }
    let (rw, rh) = rgba.dimensions();
    for y in 0..rh {
        for x in 0..rw {
            let p = rgba.get_pixel_mut(x, y);
            let m = squircle_mask_alpha(x, y, rw, rh);
            p[3] = ((p[3] as f32) * m).round().clamp(0.0, 255.0) as u8;
        }
    }
    let (fc, fr) = fit_kitty_dims(rw, rh, cols.max(4), rows.max(2));
    let mut png_buf: Vec<u8> = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut Cursor::new(&mut png_buf), ImageFormat::Png)
        .map_err(|e| format!("编码启动图 PNG 失败: {e}"))?;
    Ok(build_kitty_png_sequence(&png_buf, image_id, fc, fr))
}

/// Render a native HD wallpaper for Kitty & Ghostty placed strictly behind terminal text (`z = -1073741825`).
pub fn load_kitty_wallpaper_sequence(
    spec: &str,
    image_id: u32,
    cols: u16,
    rows: u16,
    opacity: u8,
    theme: ThemeAccents,
) -> Option<String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || cols < 8 || rows < 4 {
        return None;
    }
    let max_w = ((cols as u32) * 12).clamp(320, 1280);
    let max_h = ((rows as u32) * 24).clamp(180, 720);

    let mut rgba = if let Some(preset_img) =
        generate_preset_wallpaper_rgba(trimmed, (max_w / 2).max(160), (max_h / 2).max(90), theme)
    {
        preset_img
    } else {
        let path = crate::config::expand_tilde(trimmed);
        if !path.is_file() || !is_decodable_image_path(&path) {
            return None;
        }
        let meta = fs::metadata(&path).ok()?;
        if meta.len() > MAX_PNG_BYTES {
            return None;
        }
        let decoded = ImageReader::open(&path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()?
            .to_rgba8();
        let (sw, sh) = decoded.dimensions();
        if sw == 0 || sh == 0 {
            return None;
        }
        let target_aspect = (cols as f64) / ((rows as f64) * 2.0);
        let src_aspect = (sw as f64) / (sh as f64);
        if src_aspect > target_aspect {
            let cw = ((sh as f64 * target_aspect).round() as u32).clamp(1, sw);
            let cx = (sw - cw) / 2;
            let sub = image::imageops::crop_imm(&decoded, cx, 0, cw, sh);
            fast_two_stage_resize(&*sub, max_w, max_h)
        } else {
            let ch = ((sw as f64 / target_aspect).round() as u32).clamp(1, sh);
            let cy = (sh - ch) / 2;
            let sub = image::imageops::crop_imm(&decoded, 0, cy, sw, ch);
            fast_two_stage_resize(&*sub, max_w, max_h)
        }
    };

    let (rw, rh) = rgba.dimensions();
    if rw == 0 || rh == 0 {
        return None;
    }
    let eff_alpha = ((opacity.clamp(15, 100) as f32) / 100.0).powf(1.18) * 0.72;
    let wm1 = rw.saturating_sub(1).max(1) as f32;
    let hm1 = rh.saturating_sub(1).max(1) as f32;
    for y in 0..rh {
        let v = if rh > 1 { y as f32 / hm1 } else { 0.5 };
        let edge_y = smoothstep01(v / 0.16) * smoothstep01((1.0 - v) / 0.16);
        let dy = (v - 0.58) / 0.24;
        for x in 0..rw {
            let u = if rw > 1 { x as f32 / wm1 } else { 0.5 };
            let edge_x = smoothstep01(u / 0.16) * smoothstep01((1.0 - u) / 0.16);
            let dx = (u - 0.50) / 0.34;
            let halo = 1.0 - 0.22 * (-(dx * dx + dy * dy)).exp();
            let fade = edge_x * edge_y * halo;
            let p = rgba.get_pixel_mut(x, y);
            let graded = lerp_rgb((p[0], p[1], p[2]), theme.bg, 0.08);
            p[0] = graded.0;
            p[1] = graded.1;
            p[2] = graded.2;
            p[3] = ((p[3] as f32) * eff_alpha * fade).round().clamp(0.0, 255.0) as u8;
        }
    }

    use image::codecs::png::{CompressionType, FilterType as PngFilterType, PngEncoder};
    use image::ImageEncoder;
    let mut png_buf: Vec<u8> = Vec::with_capacity((rw * rh) as usize);
    let enc = PngEncoder::new_with_quality(&mut png_buf, CompressionType::Fast, PngFilterType::Sub);
    enc.write_image(rgba.as_raw(), rw, rh, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(build_kitty_png_sequence_z(
        &png_buf,
        image_id,
        cols,
        rows,
        Some(KITTY_WALLPAPER_Z_INDEX),
    ))
}

/// Decode a PNG / JPEG / BMP image into a sharp squircle-feathered banner grid with alpha.
pub fn decode_banner_to_halfblock(
    path: &Path,
    max_cols: u16,
    max_rows: u16,
) -> Result<HalfBlockGrid, String> {
    let meta = fs::metadata(path).map_err(|e| format!("读取启动图失败: {e}"))?;
    if meta.len() > MAX_PNG_BYTES {
        return Err("启动图超过 16 MB 限制".to_string());
    }
    let reader = ImageReader::open(path)
        .map_err(|e| format!("打开启动图失败: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("识别启动图格式失败: {e}"))?;
    let rgba = reader
        .decode()
        .map_err(|e| format!("解码启动图失败: {e}"))?
        .to_rgba8();
    let (sw, sh) = rgba.dimensions();
    if sw == 0 || sh == 0 {
        return Err("启动图尺寸无效".to_string());
    }
    let box_w = max_cols.max(2) as f64;
    let box_h = (max_rows.max(1) as f64) * 2.0;
    let scale = (box_w / sw as f64).min(box_h / sh as f64);
    let tw = ((sw as f64 * scale).round() as u32).clamp(1, max_cols.max(2) as u32);
    let th = ((sh as f64 * scale).round() as u32).clamp(1, (max_rows.max(1) as u32) * 2);
    let resized = fast_two_stage_resize(&rgba, tw, th);
    let mut crisp = if th >= 20 {
        apply_micro_contrast(&resized, 0.08)
    } else {
        resized
    };
    for y in 0..th {
        for x in 0..tw {
            let p = crisp.get_pixel_mut(x, y);
            let m = squircle_mask_alpha(x, y, tw, th);
            p[3] = ((p[3] as f32) * m).round().clamp(0.0, 255.0) as u8;
        }
    }
    Ok(rgba_to_alpha_halfblock(&crisp))
}

/// Decode a PNG / JPEG / BMP image into a TrueColor half-block (`▀`) pixel grid.
/// Works on every modern terminal (Windows Terminal, PowerShell, GNOME Terminal, SSH, tmux).
pub fn decode_image_to_halfblock(
    path: &Path,
    max_cols: u16,
    max_rows: u16,
) -> Result<HalfBlockGrid, String> {
    let meta = fs::metadata(path).map_err(|e| format!("读取图片失败: {e}"))?;
    if meta.len() > MAX_PNG_BYTES {
        return Err("图片超过 16 MB 限制".to_string());
    }
    let reader = ImageReader::open(path)
        .map_err(|e| format!("打开图片失败: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("识别图片格式失败: {e}"))?;
    let rgba = reader
        .decode()
        .map_err(|e| format!("解码图片失败: {e}"))?
        .to_rgba8();
    let (sw, sh) = rgba.dimensions();
    if sw == 0 || sh == 0 {
        return Err("图片尺寸无效".to_string());
    }

    let box_w = max_cols.max(2) as f64;
    let box_h = (max_rows.max(1) as f64) * 2.0;
    let scale = (box_w / sw as f64).min(box_h / sh as f64);
    let tw = ((sw as f64 * scale).round() as u32).clamp(1, max_cols.max(2) as u32);
    let th = ((sh as f64 * scale).round() as u32).clamp(1, (max_rows.max(1) as u32) * 2);

    let resized = image::imageops::resize(&rgba, tw, th, FilterType::Triangle);
    let grid_h = th.div_ceil(2) as u16;
    let grid_w = tw as u16;
    let mut cells = Vec::with_capacity((grid_w as usize) * (grid_h as usize));

    for row in 0..grid_h {
        let top_y = (row as u32) * 2;
        let bot_y = top_y + 1;
        for col in 0..grid_w {
            let top = {
                let p = resized.get_pixel(col as u32, top_y);
                (p[3] >= 64).then_some((p[0], p[1], p[2]))
            };
            let bot = if bot_y < th {
                let p = resized.get_pixel(col as u32, bot_y);
                (p[3] >= 64).then_some((p[0], p[1], p[2]))
            } else {
                None
            };
            cells.push((top, bot));
        }
    }

    Ok(HalfBlockGrid {
        width: grid_w,
        height: grid_h,
        cells,
        alphas: Vec::new(),
    })
}

/// Add a soft radial alpha glow halo around any crisp bitmap glyph/sprite.
fn add_alpha_halo(
    base: &image::RgbaImage,
    glow_color_fn: impl Fn(u32, u32) -> (u8, u8, u8),
    halo_strength: f32,
) -> image::RgbaImage {
    let (w, h) = base.dimensions();
    image::RgbaImage::from_fn(w, h, |x, y| {
        let cur = *base.get_pixel(x, y);
        if cur[3] > 0 {
            return cur;
        }
        let mut best = 0.0f32;
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx >= 0 && ny >= 0 && (nx as u32) < w && (ny as u32) < h {
                    let na = base.get_pixel(nx as u32, ny as u32)[3] as f32 / 255.0;
                    if na > 0.0 {
                        let d2 = (dx * dx + dy * dy) as f32;
                        let fall = (-d2 * 0.62).exp() * na;
                        if fall > best {
                            best = fall;
                        }
                    }
                }
            }
        }
        let a = (best * halo_strength * 255.0).round().clamp(0.0, 255.0) as u8;
        if a < 12 {
            image::Rgba([0, 0, 0, 0])
        } else {
            let gc = glow_color_fn(x, y);
            image::Rgba([gc.0, gc.1, gc.2, a])
        }
    })
}

fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let c1 = wx * vx + wy * vy;
    if c1 <= 0.0 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let c2 = vx * vx + vy * vy;
    if c2 <= c1 {
        return ((px - bx).powi(2) + (py - by).powi(2)).sqrt();
    }
    let t = c1 / c2;
    let proj_x = ax + t * vx;
    let proj_y = ay + t * vy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

fn preset_banner_dims(preset: &str) -> Option<(u16, u16)> {
    match preset.trim().to_ascii_lowercase().as_str() {
        "preset:qcin" => Some((48, 7)),
        "preset:portal" => Some((34, 7)),
        "preset:bolt" => Some((28, 7)),
        "preset:crab" => Some((32, 7)),
        "preset:cat" => Some((30, 7)),
        _ => None,
    }
}

fn composite_sprite_with_glow(
    fg: &image::RgbaImage,
    glow_src: &image::RgbaImage,
    blur_rx: u32,
    blur_ry: u32,
) -> image::RgbaImage {
    let glow = blur_rgba_box_3pass(glow_src, blur_rx, blur_ry);
    let (w, h) = fg.dimensions();
    image::RgbaImage::from_fn(w, h, |x, y| {
        let f = fg.get_pixel(x, y);
        let b = glow.get_pixel(x, y);
        let sa = f[3] as f32 / 255.0;
        let da = b[3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 0.015 {
            image::Rgba([0, 0, 0, 0])
        } else {
            let r = (f[0] as f32 * sa + b[0] as f32 * da * (1.0 - sa)) / out_a;
            let g = (f[1] as f32 * sa + b[1] as f32 * da * (1.0 - sa)) / out_a;
            let bl = (f[2] as f32 * sa + b[2] as f32 * da * (1.0 - sa)) / out_a;
            image::Rgba([
                r.round().clamp(0.0, 255.0) as u8,
                g.round().clamp(0.0, 255.0) as u8,
                bl.round().clamp(0.0, 255.0) as u8,
                (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
            ])
        }
    })
}

const QCIN_BANNER_ART: &[&str] = &[
    "................................................",
    "....######......######.....######...##....##....",
    "...##....##....##....##......##.....###...##....",
    "...##....##....##............##.....####..##....",
    "...##....##....##............##.....##.##.##....",
    "...##..#.##....##............##.....##..####....",
    "...##...###....##....##......##.....##...###....",
    "....#######.....######.....######...##....##....",
    ".........##.....................................",
    "................................................",
    "...==========================================...",
    "................................................",
    "................................................",
    "................................................",
];

const CRAB_BANNER_SPRITE: &[&str] = &[
    "................................",
    ".....CCC................CCC.....",
    "....CCCCC....OOOOOO....CCCCC....",
    "....CC..CC.OOOOOOOOOO.CC..CC....",
    "....CC...OOOOOOOOOOOOOO...CC....",
    ".....OOOOOOOOOOOOOOOOOOOOOO.....",
    ".....OOOOHHHHHHHHHHHHHHOOOO.....",
    ".....OOOCCCCCBBBBBBCCCCCOOO.....",
    ".....OOOOWBOOOOOOOOBWOOOOOO.....",
    "......OOOOOOOOOOOOOOOOOOOO......",
    "....OOO...OOOOOOOOOOOO...OOO....",
    "...OOO....OOO......OOO....OOO...",
    "..OO......OO........OO......OO..",
    "................................",
];

const CAT_BANNER_SPRITE: &[&str] = &[
    "..............................",
    "....BB..................BB....",
    "...BPBB................BBPB...",
    "...BPPBBBBBBBBBBBBBBBBBBPPB...",
    "...BBBBBBBBBBBBBBBBBBBBBBBB...",
    "..BBBBBBCCCBBBBBBBBCCCBBBBBB..",
    "..BBBBBBCWCBBBBBBBBCWCBBBBBB..",
    ".WBBBBBBBBBBBBPPBBBBBBBBBBBBW.",
    "..BBBBBBBBBBBBBBBBBBBBBBBBBB..",
    ".W..BBBBBBBBWWBBWWBBBBBBBB..W.",
    "....BBBBBBBBBBBBBBBBBBBBBB....",
    ".....BBBBBBBBBBBBBBBBBBBB.....",
    "......BBBBBBBBBBBBBBBBBB......",
    "..............................",
];

/// Render a built-in preset banner at 8x HD resolution with true alpha transparency
/// so it floats cleanly over Kitty/Ghostty HD wallpapers with zero dark rectangular box.
fn generate_kitty_preset_banner_rgba(
    preset: &str,
    theme: ThemeAccents,
) -> Option<image::RgbaImage> {
    const S: u32 = 8;
    match preset.trim().to_ascii_lowercase().as_str() {
        "preset:qcin" => {
            let lw = 48u32;
            let lh = 14u32;
            let w = lw * S;
            let h = lh * S;
            let mut fg = image::RgbaImage::new(w, h);
            let mut glow = image::RgbaImage::new(w, h);
            for y in 0..h {
                let ly = y / S;
                let fy = (y % S) as f32 / S as f32;
                for x in 0..w {
                    let lx = x / S;
                    let ch = QCIN_BANNER_ART
                        .get(ly as usize)
                        .and_then(|r| r.as_bytes().get(lx as usize))
                        .copied()
                        .unwrap_or(b'.');
                    let u = x as f32 / (w - 1) as f32;
                    let grad = if u < 0.5 {
                        lerp_rgb(theme.cyan, theme.violet, u * 2.0)
                    } else {
                        lerp_rgb(theme.violet, theme.pink, (u - 0.5) * 2.0)
                    };
                    match ch {
                        b'#' => {
                            let sheen = if ly <= 2 {
                                0.36 - fy * 0.08
                            } else if ly >= 7 {
                                -0.10 - fy * 0.04
                            } else {
                                0.08
                            };
                            let col = if sheen >= 0.0 {
                                lerp_rgb(grad, (250, 252, 255), sheen)
                            } else {
                                lerp_rgb(grad, theme.bg, -sheen)
                            };
                            fg.put_pixel(x, y, image::Rgba([col.0, col.1, col.2, 255]));
                            glow.put_pixel(x, y, image::Rgba([grad.0, grad.1, grad.2, 165]));
                        }
                        b'=' => {
                            let edge = 1.0 - ((u - 0.5).abs() * 2.0).powi(2);
                            let v_soft = 1.0 - ((fy - 0.5).abs() * 2.0).powi(2);
                            let a = (edge.clamp(0.18, 1.0) * v_soft.clamp(0.2, 1.0) * 235.0) as u8;
                            fg.put_pixel(x, y, image::Rgba([grad.0, grad.1, grad.2, a]));
                            glow.put_pixel(
                                x,
                                y,
                                image::Rgba([grad.0, grad.1, grad.2, (edge.clamp(0.0, 1.0) * 145.0) as u8]),
                            );
                        }
                        _ => {}
                    }
                }
            }
            Some(composite_sprite_with_glow(&fg, &glow, 5, 5))
        }
        "preset:portal" => {
            let w = 34 * S;
            let h = 14 * S;
            Some(image::RgbaImage::from_fn(w, h, |x, y| {
                let u = (x as f32 + 0.5) / w as f32;
                let v = (y as f32 + 0.5) / h as f32;
                let dx = (u - 0.5) * 2.25;
                let dy = (v - 0.5) * 2.15;
                let r = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx);
                let ring = (-((r - 0.56) * 7.8).powi(2)).exp();
                let swirl = ((ang * 2.0 + r * 5.2).cos() * 0.5 + 0.5).powf(2.0);
                let inner_core = if r < 0.34 { 1.0 - (r / 0.34).powi(2) } else { 0.0 };
                let disk = (-((dy * 3.8).powi(2) + (dx * 0.72).powi(2))).exp()
                    * (if r > 0.30 { 1.0 } else { 0.35 });
                let col_ring = lerp_rgb(theme.cyan, theme.violet, swirl);
                let col_disk = lerp_rgb(theme.pink, theme.cyan, u.clamp(0.0, 1.0));
                let cr = col_ring.0 as f32 * ring
                    + col_disk.0 as f32 * disk * 0.85
                    + 255.0 * (ring * swirl * 0.25);
                let cg = col_ring.1 as f32 * ring
                    + col_disk.1 as f32 * disk * 0.85
                    + 255.0 * (ring * swirl * 0.25);
                let cb = col_ring.2 as f32 * ring
                    + col_disk.2 as f32 * disk * 0.85
                    + 255.0 * (ring * swirl * 0.25);
                let alpha = (ring * 0.95 + disk * 0.82 + inner_core * 0.70).clamp(0.0, 1.0);
                let a8 = (alpha * 255.0).round() as u8;
                if a8 < 4 {
                    image::Rgba([0, 0, 0, 0])
                } else if inner_core > 0.6 && ring < 0.25 {
                    let core_c = lerp_rgb(theme.bg, theme.violet, 0.14);
                    image::Rgba([core_c.0, core_c.1, core_c.2, (alpha * 240.0) as u8])
                } else {
                    image::Rgba([
                        cr.clamp(0.0, 255.0) as u8,
                        cg.clamp(0.0, 255.0) as u8,
                        cb.clamp(0.0, 255.0) as u8,
                        a8,
                    ])
                }
            }))
        }
        "preset:bolt" => {
            let w = 28 * S;
            let h = 14 * S;
            Some(image::RgbaImage::from_fn(w, h, |x, y| {
                let u = (x as f32 + 0.5) / w as f32;
                let v = (y as f32 + 0.5) / h as f32;
                let d1 = dist_to_segment(u, v, 0.58, 0.08, 0.30, 0.50);
                let d2 = dist_to_segment(u, v, 0.30, 0.50, 0.66, 0.50);
                let d3 = dist_to_segment(u, v, 0.66, 0.50, 0.40, 0.92);
                let d = d1.min(d2).min(d3);
                let core = (-(d * 19.0).powi(2)).exp();
                let corona = (-(d * 6.5).powi(2)).exp();
                let grad = lerp_rgb(theme.cyan, theme.violet, v.clamp(0.0, 1.0));
                let col = lerp_rgb(grad, (248, 252, 255), core * 0.85);
                let s1 = (((u - 4.5 / 28.0).powi(2) + (v - 4.5 / 14.0).powi(2)).sqrt() * 24.0).powi(2);
                let s2 = (((u - 23.5 / 28.0).powi(2) + (v - 9.5 / 14.0).powi(2)).sqrt() * 24.0).powi(2);
                let s3 = (((u - 21.5 / 28.0).powi(2) + (v - 2.5 / 14.0).powi(2)).sqrt() * 24.0).powi(2);
                let spark = ((-s1).exp()).max((-s2).exp()).max((-s3).exp()) * 0.9;
                let a = (core * 0.95 + corona * 0.68 + spark).clamp(0.0, 1.0);
                let a8 = (a * 255.0).round() as u8;
                if a8 < 4 {
                    image::Rgba([0, 0, 0, 0])
                } else {
                    let sc = if spark > core && spark > corona {
                        theme.pink
                    } else {
                        col
                    };
                    image::Rgba([sc.0, sc.1, sc.2, a8])
                }
            }))
        }
        "preset:crab" => {
            let lw = 32u32;
            let lh = 14u32;
            let w = lw * S;
            let h = lh * S;
            let mut fg = image::RgbaImage::new(w, h);
            let mut glow = image::RgbaImage::new(w, h);
            for y in 0..h {
                let ly = y / S;
                for x in 0..w {
                    let lx = x / S;
                    let ch = CRAB_BANNER_SPRITE[ly as usize].as_bytes()[lx as usize];
                    let p = match ch {
                        b'O' => {
                            let c = lerp_rgb((250, 118, 52), (214, 68, 26), y as f32 / (h - 1) as f32);
                            Some(image::Rgba([c.0, c.1, c.2, 255]))
                        }
                        b'C' => Some(image::Rgba([theme.cyan.0, theme.cyan.1, theme.cyan.2, 255])),
                        b'H' => Some(image::Rgba([255, 178, 116, 255])),
                        b'W' => Some(image::Rgba([248, 250, 255, 255])),
                        b'B' => Some(image::Rgba([18, 20, 30, 255])),
                        _ => None,
                    };
                    if let Some(px) = p {
                        fg.put_pixel(x, y, px);
                        glow.put_pixel(x, y, image::Rgba([250, 108, 48, 145]));
                    }
                }
            }
            Some(composite_sprite_with_glow(&fg, &glow, 5, 5))
        }
        "preset:cat" => {
            let lw = 30u32;
            let lh = 14u32;
            let w = lw * S;
            let h = lh * S;
            let mut fg = image::RgbaImage::new(w, h);
            let mut glow = image::RgbaImage::new(w, h);
            for y in 0..h {
                let ly = y / S;
                for x in 0..w {
                    let lx = x / S;
                    let ch = CAT_BANNER_SPRITE[ly as usize].as_bytes()[lx as usize];
                    let p = match ch {
                        b'B' => {
                            let rim = if lx <= 4 || lx >= 25 || ly <= 3 {
                                0.28
                            } else {
                                0.08
                            };
                            let c = lerp_rgb((28, 30, 48), theme.violet, rim);
                            Some(image::Rgba([c.0, c.1, c.2, 255]))
                        }
                        b'P' => Some(image::Rgba([theme.pink.0, theme.pink.1, theme.pink.2, 255])),
                        b'C' => Some(image::Rgba([theme.cyan.0, theme.cyan.1, theme.cyan.2, 255])),
                        b'W' => Some(image::Rgba([242, 248, 255, 255])),
                        _ => None,
                    };
                    if let Some(px) = p {
                        let gc = lerp_rgb(theme.violet, theme.cyan, x as f32 / (w - 1) as f32);
                        fg.put_pixel(x, y, px);
                        glow.put_pixel(x, y, image::Rgba([gc.0, gc.1, gc.2, 160]));
                    }
                }
            }
            Some(composite_sprite_with_glow(&fg, &glow, 5, 5))
        }
        _ => None,
    }
}

/// Encode a built-in preset banner as a true-transparent HD Kitty Graphics APC sequence (`z=0`, `C=1`).
pub fn load_kitty_preset_banner_sequence(
    spec: &str,
    image_id: u32,
    cols: u16,
    rows: u16,
    theme: ThemeAccents,
) -> Option<String> {
    let rgba = generate_kitty_preset_banner_rgba(spec, theme)?;
    let (w, h) = rgba.dimensions();
    use image::codecs::png::{CompressionType, FilterType as PngFilterType, PngEncoder};
    use image::ImageEncoder;
    let mut png_buf: Vec<u8> = Vec::with_capacity((w * h) as usize);
    let enc = PngEncoder::new_with_quality(&mut png_buf, CompressionType::Fast, PngFilterType::Sub);
    enc.write_image(rgba.as_raw(), w, h, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(build_kitty_png_sequence_z(
        &png_buf,
        image_id,
        cols.max(4),
        rows.max(2),
        Some(0),
    ))
}

/// Built-in theme-adaptive alpha-composited start-screen banners:
/// `preset:qcin` | `preset:portal` | `preset:bolt` | `preset:crab` | `preset:cat`.
pub fn preset_banner_grid(preset: &str, theme: ThemeAccents) -> Option<HalfBlockGrid> {
    match preset.trim().to_ascii_lowercase().as_str() {
        "preset:qcin" => {
            let w = 48u32;
            let h = 14u32;
            let base = image::RgbaImage::from_fn(w, h, |x, y| {
                let ch = QCIN_BANNER_ART
                    .get(y as usize)
                    .and_then(|r| r.as_bytes().get(x as usize))
                    .copied()
                    .unwrap_or(b'.');
                let u = x as f32 / (w - 1) as f32;
                let grad = if u < 0.5 {
                    lerp_rgb(theme.cyan, theme.violet, u * 2.0)
                } else {
                    lerp_rgb(theme.violet, theme.pink, (u - 0.5) * 2.0)
                };
                match ch {
                    b'#' => {
                        let sheen = if y <= 2 { 0.36 } else if y >= 7 { -0.10 } else { 0.08 };
                        let col = if sheen >= 0.0 {
                            lerp_rgb(grad, (250, 252, 255), sheen)
                        } else {
                            lerp_rgb(grad, theme.bg, -sheen)
                        };
                        image::Rgba([col.0, col.1, col.2, 255])
                    }
                    b'=' => {
                        let edge = 1.0 - ((u - 0.5).abs() * 2.0).powi(2);
                        let a = (edge.clamp(0.18, 1.0) * 235.0) as u8;
                        image::Rgba([grad.0, grad.1, grad.2, a])
                    }
                    _ => image::Rgba([0, 0, 0, 0]),
                }
            });
            let haloed = add_alpha_halo(
                &base,
                |x, _| {
                    let u = x as f32 / (w - 1) as f32;
                    if u < 0.5 {
                        lerp_rgb(theme.cyan, theme.violet, u * 2.0)
                    } else {
                        lerp_rgb(theme.violet, theme.pink, (u - 0.5) * 2.0)
                    }
                },
                0.42,
            );
            Some(rgba_to_alpha_halfblock(&haloed))
        }
        "preset:portal" => {
            let w = 34u32;
            let h = 14u32;
            let img = image::RgbaImage::from_fn(w, h, |x, y| {
                let u = (x as f32 + 0.5) / w as f32;
                let v = (y as f32 + 0.5) / h as f32;
                let dx = (u - 0.5) * 2.25;
                let dy = (v - 0.5) * 2.15;
                let r = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx);
                let ring = (-((r - 0.56) * 7.8).powi(2)).exp();
                let swirl = ((ang * 2.0 + r * 5.2).cos() * 0.5 + 0.5).powf(2.0);
                let inner_core = if r < 0.34 { 1.0 - (r / 0.34).powi(2) } else { 0.0 };
                let disk = (-((dy * 3.8).powi(2) + (dx * 0.72).powi(2))).exp()
                    * (if r > 0.30 { 1.0 } else { 0.35 });
                let col_ring = lerp_rgb(theme.cyan, theme.violet, swirl);
                let col_disk = lerp_rgb(theme.pink, theme.cyan, (u).clamp(0.0, 1.0));
                let cr = col_ring.0 as f32 * ring + col_disk.0 as f32 * disk * 0.85
                    + 255.0 * (ring * swirl * 0.25);
                let cg = col_ring.1 as f32 * ring + col_disk.1 as f32 * disk * 0.85
                    + 255.0 * (ring * swirl * 0.25);
                let cb = col_ring.2 as f32 * ring + col_disk.2 as f32 * disk * 0.85
                    + 255.0 * (ring * swirl * 0.25);
                let alpha = (ring * 0.95 + disk * 0.82 + inner_core * 0.70).clamp(0.0, 1.0);
                if inner_core > 0.6 && ring < 0.25 {
                    let core_c = lerp_rgb(theme.bg, theme.violet, 0.14);
                    image::Rgba([core_c.0, core_c.1, core_c.2, (alpha * 240.0) as u8])
                } else {
                    image::Rgba([
                        cr.clamp(0.0, 255.0) as u8,
                        cg.clamp(0.0, 255.0) as u8,
                        cb.clamp(0.0, 255.0) as u8,
                        (alpha * 255.0) as u8,
                    ])
                }
            });
            Some(rgba_to_alpha_halfblock(&img))
        }
        "preset:bolt" => {
            let w = 28u32;
            let h = 14u32;
            let img = image::RgbaImage::from_fn(w, h, |x, y| {
                let u = (x as f32 + 0.5) / w as f32;
                let v = (y as f32 + 0.5) / h as f32;
                let d1 = dist_to_segment(u, v, 0.58, 0.08, 0.30, 0.50);
                let d2 = dist_to_segment(u, v, 0.30, 0.50, 0.66, 0.50);
                let d3 = dist_to_segment(u, v, 0.66, 0.50, 0.40, 0.92);
                let d = d1.min(d2).min(d3);
                let core = (-(d * 19.0).powi(2)).exp();
                let corona = (-(d * 6.5).powi(2)).exp();
                let grad = lerp_rgb(theme.cyan, theme.violet, v.clamp(0.0, 1.0));
                let col = lerp_rgb(grad, (248, 252, 255), core * 0.85);
                let spark = if (x == 4 && y == 4) || (x == 23 && y == 9) || (x == 21 && y == 2) {
                    0.9
                } else {
                    0.0
                };
                let a = (core * 0.95 + corona * 0.68 + spark).clamp(0.0, 1.0);
                let sc = if spark > 0.0 { theme.pink } else { col };
                image::Rgba([sc.0, sc.1, sc.2, (a * 255.0) as u8])
            });
            Some(rgba_to_alpha_halfblock(&img))
        }
        "preset:crab" => {
            let base = image::RgbaImage::from_fn(32, 14, |x, y| {
                let ch = CRAB_BANNER_SPRITE[y as usize].as_bytes()[x as usize];
                match ch {
                    b'O' => {
                        let c = lerp_rgb((250, 118, 52), (214, 68, 26), y as f32 / 13.0);
                        image::Rgba([c.0, c.1, c.2, 255])
                    }
                    b'C' => image::Rgba([theme.cyan.0, theme.cyan.1, theme.cyan.2, 255]),
                    b'H' => image::Rgba([255, 178, 116, 255]),
                    b'W' => image::Rgba([248, 250, 255, 255]),
                    b'B' => image::Rgba([18, 20, 30, 255]),
                    _ => image::Rgba([0, 0, 0, 0]),
                }
            });
            let haloed = add_alpha_halo(&base, |_, _| (250, 108, 48), 0.34);
            Some(rgba_to_alpha_halfblock(&haloed))
        }
        "preset:cat" => {
            let base = image::RgbaImage::from_fn(30, 14, |x, y| {
                let ch = CAT_BANNER_SPRITE[y as usize].as_bytes()[x as usize];
                match ch {
                    b'B' => {
                        let rim = if x <= 4 || x >= 25 || y <= 3 { 0.28 } else { 0.08 };
                        let c = lerp_rgb((28, 30, 48), theme.violet, rim);
                        image::Rgba([c.0, c.1, c.2, 255])
                    }
                    b'P' => image::Rgba([theme.pink.0, theme.pink.1, theme.pink.2, 255]),
                    b'C' => image::Rgba([theme.cyan.0, theme.cyan.1, theme.cyan.2, 255]),
                    b'W' => image::Rgba([242, 248, 255, 255]),
                    _ => image::Rgba([0, 0, 0, 0]),
                }
            });
            let haloed = add_alpha_halo(
                &base,
                |x, _| lerp_rgb(theme.violet, theme.cyan, x as f32 / 29.0),
                0.38,
            );
            Some(rgba_to_alpha_halfblock(&haloed))
        }
        _ => None,
    }
}

/// Built-in compact pixel-art DIY presets (`preset:qcin`, `preset:portal`, `preset:bolt`, `preset:crab`, `preset:cat`).
#[cfg(test)]
pub fn preset_halfblock_grid(preset: &str) -> Option<HalfBlockGrid> {
    preset_banner_grid(preset, ThemeAccents::default())
}

pub fn load_banner(
    spec: &str,
    max_cols: u16,
    max_rows: u16,
    kitty_supported: bool,
    theme: ThemeAccents,
) -> RenderedBanner {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return RenderedBanner::None;
    }
    if kitty_supported {
        if let Some((pw, ph)) = preset_banner_dims(trimmed) {
            let (cols, rows) = fit_kitty_dims(
                pw as u32,
                (ph as u32) * 2,
                max_cols.max(4),
                max_rows.max(2),
            );
            return RenderedBanner::KittyPreset {
                spec: trimmed.to_ascii_lowercase(),
                cols,
                rows,
            };
        }
    }
    if let Some(grid) = preset_banner_grid(trimmed, theme) {
        return RenderedBanner::HalfBlock(grid);
    }
    let path = crate::config::expand_tilde(trimmed);
    if !path.is_file() {
        return RenderedBanner::None;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if ext == "txt" || ext == "ans" {
        if let Ok(meta) = fs::metadata(&path) {
            if meta.len() <= 64 * 1024 {
                if let Ok(text) = fs::read_to_string(&path) {
                    let lines: Vec<String> = text
                        .lines()
                        .take(max_rows.clamp(1, 16) as usize)
                        .map(|l| l.chars().take(120).collect())
                        .collect();
                    if !lines.is_empty() {
                        return RenderedBanner::TextArt(lines);
                    }
                }
            }
        }
        return RenderedBanner::None;
    }
    if !is_decodable_image_path(&path) {
        return RenderedBanner::None;
    }
    if kitty_supported {
        let (w, h) = read_image_dimensions(&path).unwrap_or((max_cols as u32, max_rows as u32 * 2));
        let (cols, rows) = fit_kitty_dims(w, h, max_cols.max(4), max_rows.max(2));
        return RenderedBanner::KittyFile { path, cols, rows };
    }
    match decode_banner_to_halfblock(&path, max_cols, max_rows) {
        Ok(grid) => RenderedBanner::HalfBlock(grid),
        Err(_) => RenderedBanner::None,
    }
}

/// Extract existing `.png` file paths referenced in an Agent's visible screen text.
pub fn extract_png_paths_from_text(text: &str, base_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for token in text.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | ':' | '<' | '>'
            )
        });
        let lower = cleaned.to_ascii_lowercase();
        if !(lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".bmp"))
        {
            continue;
        }
        let candidate = if cleaned.starts_with('~') {
            crate::config::expand_tilde(cleaned)
        } else {
            let p = PathBuf::from(cleaned);
            if p.is_absolute() {
                p
            } else {
                base_dir.join(p)
            }
        };
        if candidate.is_file() {
            let abs = fs::canonicalize(&candidate).unwrap_or(candidate);
            if seen.insert(abs.clone()) {
                out.push(abs);
            }
        }
    }
    out
}

fn make_candidate(path: PathBuf, source: &'static str) -> Option<MediaCandidate> {
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_PNG_BYTES {
        return None;
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image.png")
        .to_string();
    let modified_at = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dimensions = read_image_dimensions(&path);
    Some(MediaCandidate {
        path,
        name,
        dimensions,
        size_bytes: meta.len(),
        modified_at,
        source,
    })
}

fn scan_images_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 || out.len() >= 80 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        if p.is_dir() {
            if matches!(
                name_s.as_ref(),
                ".git" | "target" | "node_modules" | ".venv" | "dist" | "build" | ".next"
            ) || name_s.starts_with('.')
            {
                continue;
            }
            scan_images_recursive(&p, depth - 1, out);
        } else if is_decodable_image_path(&p) {
            out.push(p);
        }
    }
}

/// Discover PNG/JPEG/BMP images from PTY output references, active session directory, and screenshot cache.
pub fn discover_media_candidates(session_dir: &Path, screen_text: &str) -> Vec<MediaCandidate> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut items: Vec<MediaCandidate> = Vec::new();

    for p in extract_png_paths_from_text(screen_text, session_dir) {
        if seen.insert(p.clone()) {
            if let Some(c) = make_candidate(p, "终端引用") {
                items.push(c);
            }
        }
    }

    let shot_path = std::env::temp_dir().join("qcin-preview.png");
    if shot_path.is_file() {
        let abs = fs::canonicalize(&shot_path).unwrap_or(shot_path);
        if seen.insert(abs.clone()) {
            if let Some(c) = make_candidate(abs, "桌面截图") {
                items.push(c);
            }
        }
    }

    if session_dir.is_dir() {
        let mut found = Vec::new();
        scan_images_recursive(session_dir, 3, &mut found);
        for p in found {
            let abs = fs::canonicalize(&p).unwrap_or(p);
            if seen.insert(abs.clone()) {
                if let Some(c) = make_candidate(abs, "项目目录") {
                    items.push(c);
                }
            }
        }
    }

    items.sort_by_key(|c| std::cmp::Reverse(c.modified_at));
    items.truncate(40);
    items
}

/// Capture a desktop screenshot to `/tmp/qcin-preview.png` using native OS tools.
pub fn capture_desktop_screenshot() -> Result<PathBuf, String> {
    let out = std::env::temp_dir().join("qcin-preview.png");
    let out_str = out.to_string_lossy().to_string();

    #[cfg(target_os = "macos")]
    let candidates: Vec<(&str, Vec<&str>)> = vec![("screencapture", vec!["-x", &out_str])];

    #[cfg(target_os = "windows")]
    let candidates: Vec<(&str, Vec<&str>)> = vec![];

    #[cfg(all(unix, not(target_os = "macos")))]
    let candidates: Vec<(&str, Vec<&str>)> = vec![
        ("grim", vec![&out_str]),
        ("gnome-screenshot", vec!["-f", &out_str]),
        ("spectacle", vec!["-b", "-n", "-o", &out_str]),
        ("scrot", vec!["-o", &out_str]),
    ];

    for (bin, args) in candidates {
        if let Ok(status) = Command::new(bin)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if status.success() && out.is_file() {
                return Ok(out);
            }
        }
    }
    Err("未找到可用的系统截屏工具 (grim / gnome-screenshot / spectacle / screencapture)".to_string())
}

pub fn make_draft_attachment(path: &Path, from_clipboard: bool) -> Option<DraftAttachment> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = abs
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();
    let is_image = is_image_path(&abs);
    let dimensions = if is_image {
        read_image_dimensions(&abs)
    } else {
        None
    };
    Some(DraftAttachment {
        path: abs,
        name,
        is_image,
        size_bytes: meta.len(),
        dimensions,
        from_clipboard,
    })
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn decode_file_uri_or_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("file://") {
        let decoded = percent_decode(rest);
        // Handle Windows file:///C:/...
        let win_stripped = decoded.strip_prefix('/').filter(|s| {
            let b = s.as_bytes();
            b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
        });
        if let Some(win) = win_stripped {
            return PathBuf::from(win);
        }
        if let Some(local) = decoded.strip_prefix("localhost/") {
            return PathBuf::from(format!("/{local}"));
        }
        return PathBuf::from(decoded);
    }
    crate::config::expand_tilde(trimmed)
}

fn split_pasted_tokens(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    // Multi-line uri-list / drag-and-drop paths
    if trimmed.contains('\n') {
        return trimmed
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                if (l.starts_with('"') && l.ends_with('"') && l.len() >= 2)
                    || (l.starts_with('\'') && l.ends_with('\'') && l.len() >= 2)
                {
                    l[1..l.len() - 1].to_string()
                } else {
                    l.to_string()
                }
            })
            .collect();
    }

    // Single-line shell-quoted or backslash-escaped tokens
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else if ch == '\\' && q == '"' {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                } else {
                    cur.push(ch);
                }
            }
            None => match ch {
                '\'' | '"' => quote = Some(ch),
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    } else {
                        cur.push('\\');
                    }
                }
                c if c.is_whitespace() => {
                    if !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                    }
                }
                _ => cur.push(ch),
            },
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

/// Strictly detect pasted file paths (`file://` URIs, quoted paths, newline-separated drops).
/// Returns non-empty ONLY when there is >= 1 token and EVERY token resolves to an existing file.
pub fn extract_pasted_file_paths(raw: &str) -> Vec<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    // Fast-path: single unquoted path containing spaces (e.g. from Windows Explorer paste)
    let direct = decode_file_uri_or_path(trimmed);
    if !trimmed.contains('\n') && direct.is_file() {
        return vec![fs::canonicalize(&direct).unwrap_or(direct)];
    }

    let tokens = split_pasted_tokens(trimmed);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(tokens.len());
    for tok in tokens {
        let p = decode_file_uri_or_path(&tok);
        if !p.is_file() {
            return Vec::new();
        }
        out.push(fs::canonicalize(&p).unwrap_or(p));
    }
    out
}

pub fn attachments_staging_dir() -> PathBuf {
    let base = dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".local")
                .join("state")
        });
    base.join("qcin").join("attachments")
}

fn unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read_cmd_output(bin: &str, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if out.status.success() && !out.stdout.is_empty() {
        Some(out.stdout)
    } else {
        None
    }
}

pub fn read_system_clipboard(staging_dir: &Path) -> ClipboardContent {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // 1. Wayland (`wl-paste`)
        if let Some(types_raw) = read_cmd_output("wl-paste", &["--list-types"]) {
            let types = String::from_utf8_lossy(&types_raw);
            if let Some((mime, ext)) = if types.lines().any(|l| l.trim() == "image/png") {
                Some(("image/png", "png"))
            } else if types.lines().any(|l| l.trim() == "image/jpeg") {
                Some(("image/jpeg", "jpg"))
            } else {
                None
            } {
                if let Some(bytes) = read_cmd_output("wl-paste", &["--no-newline", "--type", mime]) {
                    if fs::create_dir_all(staging_dir).is_ok() {
                        let dest = staging_dir.join(format!("clip-{}.{ext}", unix_ms()));
                        if fs::write(&dest, bytes).is_ok() {
                            return ClipboardContent::Image(dest);
                        }
                    }
                }
            }
            if types.lines().any(|l| l.trim() == "text/uri-list") {
                if let Some(uri_raw) =
                    read_cmd_output("wl-paste", &["--no-newline", "--type", "text/uri-list"])
                {
                    let text = String::from_utf8_lossy(&uri_raw);
                    let files = extract_pasted_file_paths(&text);
                    if !files.is_empty() {
                        return ClipboardContent::Files(files);
                    }
                }
            }
            if let Some(text_raw) = read_cmd_output("wl-paste", &["--no-newline"]) {
                let text = String::from_utf8_lossy(&text_raw).to_string();
                if !text.is_empty() {
                    return ClipboardContent::Text(text);
                }
            }
        }

        // 2. X11 (`xclip`)
        if let Some(types_raw) =
            read_cmd_output("xclip", &["-selection", "clipboard", "-t", "TARGETS", "-o"])
        {
            let types = String::from_utf8_lossy(&types_raw);
            if types.lines().any(|l| l.trim() == "image/png") {
                if let Some(bytes) =
                    read_cmd_output("xclip", &["-selection", "clipboard", "-t", "image/png", "-o"])
                {
                    if fs::create_dir_all(staging_dir).is_ok() {
                        let dest = staging_dir.join(format!("clip-{}.png", unix_ms()));
                        if fs::write(&dest, bytes).is_ok() {
                            return ClipboardContent::Image(dest);
                        }
                    }
                }
            }
            if types.lines().any(|l| l.trim() == "text/uri-list") {
                if let Some(uri_raw) = read_cmd_output(
                    "xclip",
                    &["-selection", "clipboard", "-t", "text/uri-list", "-o"],
                ) {
                    let text = String::from_utf8_lossy(&uri_raw);
                    let files = extract_pasted_file_paths(&text);
                    if !files.is_empty() {
                        return ClipboardContent::Files(files);
                    }
                }
            }
        }
        if let Some(text_raw) = read_cmd_output("xclip", &["-selection", "clipboard", "-o"]) {
            let text = String::from_utf8_lossy(&text_raw).to_string();
            if !text.is_empty() {
                return ClipboardContent::Text(text);
            }
        }
        ClipboardContent::Empty
    }

    #[cfg(target_os = "macos")]
    {
        if fs::create_dir_all(staging_dir).is_ok() {
            let dest = staging_dir.join(format!("clip-{}.png", unix_ms()));
            if Command::new("pngpaste")
                .arg(&dest)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
                && dest.is_file()
            {
                return ClipboardContent::Image(dest);
            }
            let script = format!(
                "set f to open for access (POSIX file \"{}\") with write permission\n\
                 try\nset eof f to 0\nwrite (the clipboard as «class PNGf») to f\nclose access f\non error\nclose access f\nerror \"no png\"\nend try",
                dest.display()
            );
            if Command::new("osascript")
                .args(["-e", &script])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
                && dest.is_file()
            {
                return ClipboardContent::Image(dest);
            }
        }
        if let Ok(out) = Command::new("osascript")
            .args(["-e", "POSIX path of (the clipboard as «class furl»)"])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                let files = extract_pasted_file_paths(&s);
                if !files.is_empty() {
                    return ClipboardContent::Files(files);
                }
            }
        }
        if let Ok(out) = Command::new("pbpaste").output() {
            if out.status.success() && !out.stdout.is_empty() {
                return ClipboardContent::Text(String::from_utf8_lossy(&out.stdout).to_string());
            }
        }
        ClipboardContent::Empty
    }

    #[cfg(target_os = "windows")]
    {
        let _ = fs::create_dir_all(staging_dir);
        let dest = staging_dir.join(format!("clip-{}.png", unix_ms()));
        let escaped = dest.to_string_lossy().replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             if ([System.Windows.Forms.Clipboard]::ContainsImage()) {{ \
               $img = [System.Windows.Forms.Clipboard]::GetImage(); \
               $img.Save('{escaped}', [System.Drawing.Imaging.ImageFormat]::Png); \
               Write-Output 'QCIN_IMAGE' \
             }} elseif ([System.Windows.Forms.Clipboard]::ContainsFileDropList()) {{ \
               Write-Output 'QCIN_FILES'; \
               [System.Windows.Forms.Clipboard]::GetFileDropList() | ForEach-Object {{ Write-Output $_ }} \
             }} elseif ([System.Windows.Forms.Clipboard]::ContainsText()) {{ \
               Write-Output 'QCIN_TEXT'; \
               [System.Windows.Forms.Clipboard]::GetText() \
             }}"
        );
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &ps])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(first) = text.lines().next() {
                    let marker = first.trim();
                    if marker == "QCIN_IMAGE" && dest.is_file() {
                        return ClipboardContent::Image(dest);
                    }
                    let rest = text
                        .split_once('\n')
                        .map(|(_, b)| b)
                        .unwrap_or("");
                    if marker == "QCIN_FILES" {
                        let files = extract_pasted_file_paths(rest);
                        if !files.is_empty() {
                            return ClipboardContent::Files(files);
                        }
                    } else if marker == "QCIN_TEXT" && !rest.is_empty() {
                        return ClipboardContent::Text(rest.trim_end_matches(['\r', '\n']).to_string());
                    }
                }
            }
        }
        ClipboardContent::Empty
    }
}

fn copy_attachment_into_session(src: &Path, session_dir: &Path, idx: usize) -> PathBuf {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("png");
    let mut dest = session_dir.join(format!("clipboard-{idx}.{ext}"));
    let mut bump = idx;
    while dest.exists() {
        bump += 1;
        dest = session_dir.join(format!("clipboard-{bump}.{ext}"));
    }
    if fs::copy(src, &dest).is_ok() {
        dest
    } else {
        src.to_path_buf()
    }
}

/// Dispatch draft attachments cleanly according to each Harness CLI's native convention.
pub fn compose_harness_launch_args_and_prompt(
    kind: HarnessKind,
    session_dir: &Path,
    prompt: &str,
    attachments: &[DraftAttachment],
) -> (Vec<String>, String) {
    let trimmed = prompt.trim();
    if attachments.is_empty() {
        return (Vec::new(), trimmed.to_string());
    }

    let mut resolved: Vec<(PathBuf, bool)> = Vec::with_capacity(attachments.len());
    for (i, att) in attachments.iter().enumerate() {
        let final_path = if att.from_clipboard {
            copy_attachment_into_session(&att.path, session_dir, i + 1)
        } else {
            att.path.clone()
        };
        resolved.push((final_path, att.is_image));
    }

    let base_prompt = if trimmed.is_empty() {
        "请分析附件内容"
    } else {
        trimmed
    };
    let mut extra_args = Vec::new();
    let mut prompt_refs = Vec::new();

    match kind {
        HarnessKind::Pi => {
            if !base_prompt.starts_with('/') {
                for (p, _) in &resolved {
                    extra_args.push(format!("@{}", p.display()));
                }
                return (extra_args, base_prompt.to_string());
            }
            for (p, _) in &resolved {
                prompt_refs.push(format!("@{}", p.display()));
            }
        }
        HarnessKind::Codex => {
            for (p, is_img) in &resolved {
                if *is_img {
                    extra_args.push("-i".to_string());
                    extra_args.push(p.display().to_string());
                } else {
                    prompt_refs.push(format!("@{}", p.display()));
                }
            }
        }
        HarnessKind::Claude | HarnessKind::OpenCode | HarnessKind::Generic => {
            for (p, _) in &resolved {
                prompt_refs.push(format!("@{}", p.display()));
            }
        }
    }

    let final_prompt = if prompt_refs.is_empty() {
        base_prompt.to_string()
    } else if base_prompt.starts_with('/') {
        format!("{base_prompt} {}", prompt_refs.join(" "))
    } else {
        format!("{}\n\n{base_prompt}", prompt_refs.join(" "))
    };
    (extra_args, final_prompt)
}

pub fn format_bytes_short(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_png_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut buf = vec![137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13];
        buf.extend_from_slice(b"IHDR");
        buf.extend_from_slice(&w.to_be_bytes());
        buf.extend_from_slice(&h.to_be_bytes());
        buf.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        buf
    }

    #[test]
    fn png_header_parsing_and_kitty_apc_chunking() {
        let png = sample_png_bytes(1920, 1080);
        assert_eq!(parse_png_dimensions(&png), Some((1920, 1080)));
        assert_eq!(parse_png_dimensions(b"not a png"), None);

        let seq = build_kitty_png_sequence(&png, 9042, 60, 20);
        assert!(seq.starts_with("\x1b_Ga=T,f=100,i=9042,c=60,r=20,C=1,q=2,m=0;"));
        assert!(seq.ends_with("\x1b\\"));

        let big = vec![0xABu8; 5000];
        let big_seq = build_kitty_png_sequence(&big, 7, 40, 12);
        assert!(big_seq.contains("m=1;"));
        assert!(big_seq.contains("\x1b_Gm=0;"));

        assert_eq!(build_kitty_delete_sequence(9042), "\x1b_Ga=d,d=i,i=9042,q=2;\x1b\\");
    }

    #[test]
    fn extract_png_paths_finds_referenced_files() {
        let tmp = std::env::temp_dir().join(format!("qcin-media-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let img = tmp.join("chart.png");
        fs::write(&img, sample_png_bytes(320, 240)).unwrap();

        let screen = "Saved build screenshot to `chart.png` and ignored missing.png.";
        let found = extract_png_paths_from_text(screen, &tmp);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("chart.png"));

        let cands = discover_media_candidates(&tmp, screen);
        assert!(cands.iter().any(|c| c.name == "chart.png" && c.dimensions == Some((320, 240))));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn redteam_malformed_png_and_extreme_kitty_dims_never_panics() {
        assert_eq!(parse_png_dimensions(&[]), None);
        assert_eq!(parse_png_dimensions(&[137, 80, 78, 71, 13, 10, 26, 10]), None);
        assert_eq!(parse_png_dimensions(&sample_png_bytes(0, 100)), None);
        assert_eq!(parse_png_dimensions(&sample_png_bytes(100, 0)), None);
        assert_eq!(build_kitty_png_sequence(&[], 9042, 0, 0), "");

        let tmp = std::env::temp_dir().join(format!("qcin-media-rt8-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let bad = tmp.join("bad.png");
        fs::write(&bad, b"definitely not png bytes").unwrap();
        assert!(load_kitty_png_sequence(&bad, 9042, 0, 0).is_err());

        let good = tmp.join("tiny.png");
        fs::write(&good, sample_png_bytes(1, 1)).unwrap();
        let seq = load_kitty_png_sequence(&good, 9042, 0, 0).unwrap();
        assert!(seq.contains("c=4,r=2"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn preset_banners_and_halfblock_decode_work() {
        let alt_theme = ThemeAccents {
            bg: (20, 12, 24),
            cyan: (255, 80, 180),
            violet: (100, 220, 255),
            pink: (255, 220, 80),
            working: (80, 255, 160),
        };
        for p in [
            "preset:qcin",
            "preset:portal",
            "preset:bolt",
            "preset:crab",
            "preset:cat",
        ] {
            let g = preset_halfblock_grid(p).expect("preset grid");
            assert!(g.width >= 24 && g.height >= 6, "{p} dims {}x{}", g.width, g.height);
            assert_eq!(g.cells.len(), (g.width as usize) * (g.height as usize));
            assert_eq!(g.alphas.len(), g.cells.len(), "{p} must include alpha channel");
            let g_alt = preset_banner_grid(p, alt_theme).expect("alt theme preset");
            assert_ne!(g.cells, g_alt.cells, "{p} should adapt colors to theme");
            assert!(matches!(
                load_banner(p, 48, 8, false, ThemeAccents::default()),
                RenderedBanner::HalfBlock(_)
            ));
        }
        assert_eq!(
            load_banner("", 40, 8, false, ThemeAccents::default()),
            RenderedBanner::None
        );

        let tmp = std::env::temp_dir().join(format!("qcin-hb-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let img_path = tmp.join("tiny.png");
        let img = image::RgbaImage::from_fn(24, 24, |x, y| {
            if (x + y) % 2 == 0 {
                image::Rgba([255, 0, 128, 255])
            } else {
                image::Rgba([0, 200, 255, 255])
            }
        });
        img.save(&img_path).unwrap();
        let hb = decode_image_to_halfblock(&img_path, 20, 6).expect("decode halfblock");
        assert!(hb.width >= 1 && hb.height >= 1);
        let banner_hb =
            decode_banner_to_halfblock(&img_path, 20, 6).expect("decode banner halfblock");
        assert_eq!(banner_hb.alphas.len(), banner_hb.cells.len());
        assert_eq!(banner_hb.alphas[0].0, 0, "squircle corner must be feathered to transparent");
        let center_idx =
            (banner_hb.height as usize / 2) * (banner_hb.width as usize) + (banner_hb.width as usize / 2);
        assert!(banner_hb.alphas[center_idx].0 > 200, "banner center should stay crisp & opaque");
        let kitty = load_kitty_image_sequence(&img_path, 9043, 20, 6).expect("kitty seq");
        assert!(kitty.starts_with("\x1b_Ga=T,f=100,i=9043,"));
        let kitty_banner =
            load_kitty_banner_sequence(&img_path, 9043, 20, 6).expect("kitty banner seq");
        assert!(kitty_banner.starts_with("\x1b_Ga=T,f=100,i=9043,"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn pasted_file_paths_and_harness_dispatch_work_without_false_positives() {
        let tmp = std::env::temp_dir().join(format!("qcin-att-test-{}", std::process::id()));
        let sess = tmp.join("sess");
        let _ = fs::create_dir_all(&sess);
        let spaced = tmp.join("my photo.png");
        let note = tmp.join("notes.md");
        fs::write(&spaced, sample_png_bytes(16, 16)).unwrap();
        fs::write(&note, b"hello").unwrap();

        // Normal prose/code must NOT trigger attachment detection
        assert!(extract_pasted_file_paths("hello world").is_empty());
        assert!(extract_pasted_file_paths(&format!("see {} please", note.display())).is_empty());

        // Quoted, file:// percent-encoded, and multi-line drops must resolve
        let single_quoted = format!("'{}'", spaced.display());
        assert_eq!(extract_pasted_file_paths(&single_quoted).len(), 1);
        let uri = format!("file://{}\n", spaced.to_string_lossy().replace(' ', "%20"));
        assert_eq!(extract_pasted_file_paths(&uri).len(), 1);

        let a_img = make_draft_attachment(&spaced, true).unwrap();
        let a_doc = make_draft_attachment(&note, false).unwrap();

        // Codex gets `-i <copied-clip>` for images and `@<doc>` in prompt
        let (cdx_args, cdx_prompt) =
            compose_harness_launch_args_and_prompt(HarnessKind::Codex, &sess, "", &[a_img.clone(), a_doc.clone()]);
        assert_eq!(cdx_args.len(), 2);
        assert_eq!(cdx_args[0], "-i");
        assert!(Path::new(&cdx_args[1]).starts_with(&sess));
        assert!(cdx_prompt.contains(&format!("@{}", a_doc.path.display())));
        assert!(cdx_prompt.contains("请分析附件内容"));

        // Pi gets `@<path>` args
        let (pi_args, pi_prompt) =
            compose_harness_launch_args_and_prompt(HarnessKind::Pi, &sess, "look", &[a_img, a_doc]);
        assert_eq!(pi_args.len(), 2);
        assert!(pi_args[0].starts_with('@'));
        assert_eq!(pi_prompt, "look");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wallpaper_presets_and_truecolor_blend_work() {
        let theme = ThemeAccents::default();
        let bg = theme.bg;
        for preset in [
            "preset:aurora",
            "preset:nebula",
            "preset:sunset",
            "preset:sakura",
            "preset:topo",
            "preset:wave",
        ] {
            let grid = load_wallpaper(preset, 40, 14, 60, theme).expect("preset wallpaper grid");
            assert_eq!(grid.width, 40);
            assert_eq!(grid.height, 14);
            assert_eq!(grid.cells.len(), 40 * 14);
            let visible = grid
                .cells
                .iter()
                .filter(|(t, b)| t.is_some() || b.is_some())
                .count();
            assert!(visible > 20, "{preset} had too few visible pixels: {visible}");
        }
        assert!(load_wallpaper("", 40, 14, 60, theme).is_none());
        assert!(load_wallpaper("preset:aurora", 4, 2, 60, theme).is_none());

        // Synthetic wide PNG -> cover-crop, blend toward bg based on opacity, preserve transparency
        let tmp = std::env::temp_dir().join(format!("qcin-wp-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let wide_path = tmp.join("wide.png");
        let wide = image::RgbaImage::from_fn(200, 20, |x, _| {
            image::Rgba([(x % 255) as u8, 220, 255, 255])
        });
        wide.save(&wide_path).unwrap();

        let low = load_wallpaper(&wide_path.to_string_lossy(), 24, 12, 25, theme)
            .expect("low opacity wp");
        let high = load_wallpaper(&wide_path.to_string_lossy(), 24, 12, 95, theme)
            .expect("high opacity wp");
        let dist = |c: (u8, u8, u8)| {
            (c.0 as i32 - bg.0 as i32).abs()
                + (c.1 as i32 - bg.1 as i32).abs()
                + (c.2 as i32 - bg.2 as i32).abs()
        };
        let avg_dist = |g: &HalfBlockGrid| {
            let mut sum = 0f32;
            let mut cnt = 0usize;
            for &(t, b) in &g.cells {
                if let Some(c) = t {
                    sum += dist(c) as f32;
                    cnt += 1;
                }
                if let Some(c) = b {
                    sum += dist(c) as f32;
                    cnt += 1;
                }
            }
            sum / cnt.max(1) as f32
        };
        assert!(
            avg_dist(&high) > avg_dist(&low),
            "expected high opacity farther from bg"
        );

        let trans = image::RgbaImage::from_fn(16, 16, |_, _| image::Rgba([255, 0, 0, 0]));
        let trans_grid = blend_wallpaper_rgba_to_halfblock(&trans, 16, 8, 80, bg);
        assert!(trans_grid
            .cells
            .iter()
            .all(|(t, b)| t.is_none() && b.is_none()));

        // Tiny / extreme aspect should never panic
        let tall = image::RgbaImage::from_fn(1, 50, |_, _| image::Rgba([255, 100, 180, 255]));
        let tall_path = tmp.join("tall.png");
        tall.save(&tall_path).unwrap();
        assert!(decode_image_to_wallpaper(&tall_path, 8, 4, 60, bg).is_ok());

        // Verify picker stdout parser trims newlines, skips empties, and rejects missing files
        assert_eq!(parse_picker_stdout(""), None);
        assert_eq!(parse_picker_stdout("   \n"), None);
        assert_eq!(
            parse_picker_stdout(&format!("  {}\n", tall_path.display())),
            Some(tall_path)
        );
        assert_eq!(
            parse_picker_stdout(&format!("{}\n", tmp.join("nonexistent.png").display())),
            None
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn redteam_v0516_alpha_banner_and_focus_halo_wallpaper_extreme_dims() {
        let theme = ThemeAccents::default();
        // Extreme dims & opacity boundaries on presets must never panic
        for preset in ["aurora", "cybergrid", "sakura", "none", ""] {
            for &(cols, rows) in &[(0u16, 0u16), (1, 1), (7, 3), (8, 4), (40, 12)] {
                for opacity in [0u8, 15, 75, 100, 255] {
                    if let Some(grid) = load_wallpaper(preset, cols, rows, opacity, theme) {
                        assert_eq!(grid.width, cols);
                        assert_eq!(grid.height, rows);
                        assert_eq!(grid.cells.len(), (cols as usize) * (rows as usize));
                    }
                }
            }
        }

        // Extreme aspect ratios (1x1, 160x1, 1x160) with semi-transparent RGBA PNGs
        let dir = std::env::temp_dir().join(format!("qcin_rt_media_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        for &(w, h) in &[(1u32, 1u32), (160, 1), (1, 160)] {
            let img_path = dir.join(format!("img_{w}x{h}.png"));
            let mut img = image::RgbaImage::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    img.put_pixel(x, y, image::Rgba([80, 180, 240, 180]));
                }
            }
            img.save(&img_path).expect("save png");

            assert!(decode_image_to_wallpaper(&img_path, 0, 10, 75, theme.bg).is_err());
            assert!(decode_image_to_wallpaper(&img_path, 10, 0, 75, theme.bg).is_err());
            let wp = decode_image_to_wallpaper(&img_path, 16, 6, 75, theme.bg)
                .expect("decode wallpaper");
            assert_eq!(wp.cells.len(), 16 * 6);

            let banner = decode_banner_to_halfblock(&img_path, 16, 6).expect("decode banner");
            assert_eq!(banner.cells.len(), (banner.width as usize) * (banner.height as usize));
            assert_eq!(banner.alphas.len(), banner.cells.len());

            let kitty = load_kitty_banner_sequence(&img_path, 9099, 16, 6).expect("kitty banner");
            assert!(kitty.starts_with("\x1b_G"));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn frosted_wallpaper_smooths_checkerboard_without_mosaic_jumps() {
        let dir = std::env::temp_dir().join(format!("qcin_frosted_wp_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let img_path = dir.join("checker.png");
        let img = image::RgbaImage::from_fn(48, 48, |x, y| {
            if (x + y) % 2 == 0 {
                image::Rgba([255, 0, 128, 255])
            } else {
                image::Rgba([0, 200, 255, 255])
            }
        });
        img.save(&img_path).expect("save checker");

        let bg = ThemeAccents::default().bg;
        let wp = decode_image_to_wallpaper(&img_path, 32, 16, 75, bg).expect("frosted wp");
        assert_eq!(wp.width, 32);
        assert_eq!(wp.height, 16);
        assert_eq!(wp.cells[0], (None, None), "outer corner must melt to bg");

        let mut delta_sum = 0f32;
        let mut delta_cnt = 0usize;
        let mut visible = 0usize;
        for r in 0..16usize {
            for c in 0..32usize {
                let cur = wp.cells[r * 32 + c];
                if cur.0.is_some() || cur.1.is_some() {
                    visible += 1;
                }
                if c + 1 < 32 {
                    let nxt = wp.cells[r * 32 + c + 1];
                    if let (Some(a), Some(b)) = (cur.0, nxt.0) {
                        delta_sum += ((a.0 as i32 - b.0 as i32).abs()
                            + (a.1 as i32 - b.1 as i32).abs()
                            + (a.2 as i32 - b.2 as i32).abs()) as f32;
                        delta_cnt += 1;
                    }
                }
            }
        }
        assert!(visible > 100, "interior must remain visible: {visible}");
        let mean_delta = delta_sum / delta_cnt.max(1) as f32;
        assert!(
            mean_delta < 20.0,
            "expected silky frosted gradient (<20), got {mean_delta}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn kitty_wallpaper_sequence_uses_negative_z_index() {
        let theme = ThemeAccents::default();
        assert!(load_kitty_wallpaper_sequence("", KITTY_WALLPAPER_IMAGE_ID, 60, 20, 75, theme).is_none());
        assert!(load_kitty_wallpaper_sequence("none", KITTY_WALLPAPER_IMAGE_ID, 60, 20, 75, theme).is_none());
        assert!(load_kitty_wallpaper_sequence("preset:aurora", KITTY_WALLPAPER_IMAGE_ID, 4, 2, 75, theme).is_none());

        let preset_seq =
            load_kitty_wallpaper_sequence("preset:aurora", KITTY_WALLPAPER_IMAGE_ID, 60, 20, 75, theme)
                .expect("preset kitty wp");
        assert!(preset_seq.starts_with("\x1b_Ga=T,f=100,i=9044,c=60,r=20,C=1,z=-1073741825,q=2,"));
        assert!(preset_seq.ends_with("\x1b\\"));

        let dir = std::env::temp_dir().join(format!("qcin_kitty_wp_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let img_path = dir.join("wall.png");
        let img = image::RgbaImage::from_fn(64, 32, |x, y| {
            image::Rgba([(x * 3) as u8, (y * 6) as u8, 200, 255])
        });
        img.save(&img_path).expect("save png");

        let file_seq = load_kitty_wallpaper_sequence(
            &img_path.to_string_lossy(),
            KITTY_WALLPAPER_IMAGE_ID,
            60,
            20,
            75,
            theme,
        )
        .expect("file kitty wp");
        assert!(file_seq.starts_with("\x1b_Ga=T,f=100,i=9044,c=60,r=20,C=1,z=-1073741825,q=2,"));
        assert!(file_seq.ends_with("\x1b\\"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn kitty_preset_banners_emit_transparent_hd_png_with_no_cursor_move() {
        let theme = ThemeAccents::default();
        for p in [
            "preset:qcin",
            "preset:portal",
            "preset:bolt",
            "preset:crab",
            "preset:cat",
        ] {
            assert!(
                matches!(
                    load_banner(p, 48, 8, true, theme),
                    RenderedBanner::KittyPreset { .. }
                ),
                "{p} must return KittyPreset when kitty_supported=true"
            );
            let rgba = generate_kitty_preset_banner_rgba(p, theme).expect("hd preset rgba");
            assert_eq!(rgba.get_pixel(0, 0)[3], 0, "{p} corner must be transparent");
            assert!(
                rgba.pixels().any(|px| px[3] > 200),
                "{p} must contain opaque interior artwork"
            );
            let seq =
                load_kitty_preset_banner_sequence(p, KITTY_BANNER_IMAGE_ID, 48, 7, theme)
                    .expect("kitty preset seq");
            assert!(
                seq.starts_with("\x1b_Ga=T,f=100,i=9043,c=48,r=7,C=1,z=0,q=2,"),
                "{p} bad header: {}",
                &seq[..seq.len().min(64)]
            );
            assert!(seq.ends_with("\x1b\\"));
        }
    }

    #[test]
    fn blur_rgba_box_3pass_handles_tiny_and_transparent_images() {
        for &(w, h) in &[(1u32, 1u32), (2, 2), (16, 16)] {
            let empty = image::RgbaImage::from_pixel(w, h, image::Rgba([255, 0, 0, 0]));
            for &(rx, ry) in &[(0u32, 0u32), (1, 1), (4, 3)] {
                let out = blur_rgba_box_3pass(&empty, rx, ry);
                assert_eq!(out.dimensions(), (w, h));
                assert!(out.pixels().all(|p| p[3] == 0));
            }
        }
    }

    #[test]
    fn redteam_kitty_wallpaper_extreme_dims_and_c1_invariant() {
        let theme = ThemeAccents::default();
        // Below minimum viable terminal dimensions must cleanly return None without panic
        for &(c, r) in &[(0u16, 0u16), (1, 1), (7, 4), (8, 3)] {
            assert!(
                load_kitty_wallpaper_sequence("preset:aurora", KITTY_WALLPAPER_IMAGE_ID, c, r, 80, theme).is_none(),
                "expected None for tiny wallpaper {c}x{r}"
            );
        }
        // All 5 built-in presets at minimum valid size must emit C=1 and negative z-layer
        for preset in [
            "preset:aurora",
            "preset:sunset",
            "preset:topo",
            "preset:nebula",
            "preset:sakura",
        ] {
            let seq = load_kitty_wallpaper_sequence(preset, KITTY_WALLPAPER_IMAGE_ID, 8, 4, 80, theme)
                .expect("valid preset wallpaper seq");
            assert!(seq.contains(",C=1,"), "{preset} missing C=1 cursor protection");
            assert!(seq.contains(",z=-1073741825,"), "{preset} missing negative z-layer");
            assert!(seq.ends_with("\x1b\\"), "{preset} missing ST terminator");
        }
    }
}
