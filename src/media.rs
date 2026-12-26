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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalfBlockGrid {
    pub width: u16,
    pub height: u16,
    /// Row-major `width * height` cells: `(top_pixel_rgb, bottom_pixel_rgb)`.
    pub cells: Vec<HalfBlockCell>,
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
    TextArt(Vec<String>),
}

fn boost_and_blend_rgb(rgb: (u8, u8, u8), bg: (u8, u8, u8), weight: f32) -> (u8, u8, u8) {
    let w = weight.clamp(0.0, 1.0);
    let r = rgb.0 as f32;
    let g = rgb.1 as f32;
    let b = rgb.2 as f32;
    let lum = 0.299 * r + 0.587 * g + 0.114 * b;
    let sat = 1.08f32;
    let br = (lum + (r - lum) * sat).clamp(0.0, 255.0);
    let bgc = (lum + (g - lum) * sat).clamp(0.0, 255.0);
    let bb = (lum + (b - lum) * sat).clamp(0.0, 255.0);
    let out_r = (bg.0 as f32 + (br - bg.0 as f32) * w).round().clamp(0.0, 255.0) as u8;
    let out_g = (bg.1 as f32 + (bgc - bg.1 as f32) * w).round().clamp(0.0, 255.0) as u8;
    let out_b = (bg.2 as f32 + (bb - bg.2 as f32) * w).round().clamp(0.0, 255.0) as u8;
    (out_r, out_g, out_b)
}

fn edge_fade(col: u32, row: u32, w: u32, h: u32) -> f32 {
    let nx = if w > 1 {
        (col as f32 / (w - 1) as f32) * 2.0 - 1.0
    } else {
        0.0
    };
    let ny = if h > 1 {
        (row as f32 / (h - 1) as f32) * 2.0 - 1.0
    } else {
        0.0
    };
    let d = nx.abs().max(ny.abs());
    if d <= 0.88 {
        1.0
    } else {
        let t = ((d - 0.88) / 0.12).clamp(0.0, 1.0);
        1.0 - t * 0.75
    }
}

fn blend_wallpaper_rgba_to_halfblock(
    img: &image::RgbaImage,
    cols: u16,
    rows: u16,
    opacity: u8,
    bg_rgb: (u8, u8, u8),
) -> HalfBlockGrid {
    let alpha_base = (opacity.clamp(15, 100) as f32) / 100.0;
    let iw = img.width().max(1);
    let ih = img.height().max(1);
    let sample = |px: u32, py: u32| -> Option<(u8, u8, u8)> {
        let p = img.get_pixel(px.min(iw - 1), py.min(ih - 1));
        if p[3] < 24 {
            return None;
        }
        let fade = edge_fade(px, py, iw, ih);
        let w = (p[3] as f32 / 255.0) * alpha_base * fade;
        let rgb = boost_and_blend_rgb((p[0], p[1], p[2]), bg_rgb, w);
        let dist = (rgb.0 as i32 - bg_rgb.0 as i32).abs()
            + (rgb.1 as i32 - bg_rgb.1 as i32).abs()
            + (rgb.2 as i32 - bg_rgb.2 as i32).abs();
        (dist >= 6).then_some(rgb)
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
    }
}

fn generate_preset_wallpaper_rgba(preset: &str, w: u32, h: u32) -> Option<image::RgbaImage> {
    let w = w.max(1);
    let h = h.max(1);
    let wf = w as f32;
    let hf = h as f32;
    match preset.trim().to_ascii_lowercase().as_str() {
        "preset:nebula" => Some(image::RgbaImage::from_fn(w, h, |x, y| {
            let nx = (x as f32 / wf) * 2.0 - 1.0;
            let ny = (y as f32 / hf) * 2.0 - 1.0;
            let r = (nx * nx + ny * ny).sqrt();
            let theta = ny.atan2(nx);
            let arm1 = ((theta * 2.0 - r * 7.2).cos() * 0.5 + 0.5).powf(2.6);
            let arm2 = ((theta * 2.0 - r * 7.2 + std::f32::consts::PI).cos() * 0.5 + 0.5)
                .powf(2.8);
            let core = (-r * r * 3.8).exp();
            let ring = (-((r - 0.56).powi(2)) * 28.0).exp();
            let hash = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
            let hash = (hash ^ (hash >> 13)).wrapping_mul(1_274_126_177);
            let star = if (hash & 0x7f) == 0 {
                0.95
            } else if (hash & 0x3f) == 1 {
                0.45
            } else {
                0.0
            };
            let falloff = (1.0 - r * 0.72).clamp(0.0, 1.0);
            let cr = (arm1 * 56.0 + arm2 * 255.0 + ring * 186.0 + core * 140.0 + star * 245.0)
                * falloff
                + star * 120.0;
            let cg = (arm1 * 217.0 + arm2 * 105.0 + ring * 130.0 + core * 180.0 + star * 248.0)
                * falloff
                + star * 120.0;
            let cb = (arm1 * 255.0 + arm2 * 180.0 + ring * 255.0 + core * 255.0 + star * 255.0)
                * falloff
                + star * 135.0;
            let intensity = ((arm1 * 0.55 + arm2 * 0.50 + ring * 0.48 + core * 0.65) * falloff + star)
                .clamp(0.0, 1.0);
            image::Rgba([
                cr.clamp(0.0, 255.0) as u8,
                cg.clamp(0.0, 255.0) as u8,
                cb.clamp(0.0, 255.0) as u8,
                (intensity * 255.0) as u8,
            ])
        })),
        "preset:wave" => Some(image::RgbaImage::from_fn(w, h, |x, y| {
            let u = x as f32 / wf;
            let v = y as f32 / hf;
            let c1 = 0.28 + 0.09 * (u * 7.5).sin() + 0.04 * (u * 15.0 + 0.8).cos();
            let c2 = 0.48 + 0.11 * (u * 5.8 + 1.9).sin() + 0.05 * (u * 12.2).cos();
            let c3 = 0.70 + 0.08 * (u * 8.4 + 3.4).sin() + 0.04 * (u * 19.0 + 0.4).sin();
            let w1 = (-((v - c1) * 18.0).powi(2)).exp();
            let w2 = (-((v - c2) * 15.0).powi(2)).exp();
            let w3 = (-((v - c3) * 13.0).powi(2)).exp();
            let fill = if v > c2 {
                ((v - c2) * 1.4).clamp(0.0, 0.35)
            } else {
                0.0
            };
            let horizon = (-((v - 0.52) * 4.5).powi(2)).exp() * 0.25;
            let grid_line = if v > c1 && ((u * 24.0).fract() < 0.08 || (v * 14.0).fract() < 0.09) {
                0.24
            } else {
                0.0
            };
            let r = w1 * 56.0 + w2 * 186.0 + w3 * 255.0 + fill * 120.0 + horizon * 190.0 + grid_line * 140.0;
            let g = w1 * 217.0 + w2 * 130.0 + w3 * 105.0 + fill * 60.0 + horizon * 110.0 + grid_line * 190.0;
            let b = w1 * 255.0 + w2 * 255.0 + w3 * 180.0 + fill * 195.0 + horizon * 235.0 + grid_line * 255.0;
            let a = (w1 * 0.9 + w2 * 0.85 + w3 * 0.95 + fill + horizon + grid_line).clamp(0.0, 1.0);
            image::Rgba([
                r.clamp(0.0, 255.0) as u8,
                g.clamp(0.0, 255.0) as u8,
                b.clamp(0.0, 255.0) as u8,
                (a * 255.0) as u8,
            ])
        })),
        "preset:sakura" => Some(image::RgbaImage::from_fn(w, h, |x, y| {
            let u = x as f32 / wf;
            let v = y as f32 / hf;
            let wind = ((u * 6.0 - v * 4.5).sin() * 0.5 + 0.5).powf(2.4);
            let wind2 = ((u * 10.0 - v * 7.0 + 1.7).cos() * 0.5 + 0.5).powf(3.2);
            let mut petal = 0.0f32;
            let mut ice = 0.0f32;
            for i in 0..18u32 {
                let fi = i as f32;
                let px = ((fi * 0.618_034 + 0.13) % 1.0) * 0.92 + 0.04;
                let py = ((fi * 0.381_966 + 0.21) % 1.0) * 0.88 + 0.06;
                let dx = u - px;
                let dy = v - py;
                let rad = 0.032 + (i % 4) as f32 * 0.012;
                let d = (-(dx * dx + dy * dy) / (rad * rad)).exp();
                if i % 3 == 0 {
                    ice += d * 0.85;
                } else {
                    petal += d;
                }
            }
            let r = wind * 255.0 * 0.55 + wind2 * 205.0 * 0.45 + petal * 255.0 + ice * 148.0;
            let g = wind * 148.0 * 0.55 + wind2 * 166.0 * 0.45 + petal * 150.0 + ice * 226.0;
            let b = wind * 198.0 * 0.55 + wind2 * 247.0 * 0.45 + petal * 202.0 + ice * 255.0;
            let a = (wind * 0.38 + wind2 * 0.32 + petal * 0.78 + ice * 0.65).clamp(0.0, 1.0);
            image::Rgba([
                r.clamp(0.0, 255.0) as u8,
                g.clamp(0.0, 255.0) as u8,
                b.clamp(0.0, 255.0) as u8,
                (a * 255.0) as u8,
            ])
        })),
        _ => None,
    }
}

/// Decode a PNG / JPEG / BMP image into a sharp, terminal-blended TrueColor half-block (`▀`)
/// wallpaper using centered cover-crop matching terminal cell visual aspect ratio (1:2).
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
    let cropped = if src_aspect > target_aspect {
        let cw = ((sh as f64 * target_aspect).round() as u32).clamp(1, sw);
        let cx = (sw - cw) / 2;
        image::imageops::crop_imm(&rgba, cx, 0, cw, sh).to_image()
    } else {
        let ch = ((sw as f64 / target_aspect).round() as u32).clamp(1, sh);
        let cy = (sh - ch) / 2;
        image::imageops::crop_imm(&rgba, 0, cy, sw, ch).to_image()
    };

    let tw = (cols as u32).max(1);
    let th = ((rows as u32) * 2).max(1);
    let resized = image::imageops::resize(&cropped, tw, th, FilterType::CatmullRom);
    Ok(blend_wallpaper_rgba_to_halfblock(&resized, cols, rows, opacity, bg_rgb))
}

/// Load a DIY wallpaper (preset name or PNG/JPG/BMP path) blended softly into the terminal.
pub fn load_wallpaper(
    spec: &str,
    cols: u16,
    rows: u16,
    opacity: u8,
    bg_rgb: (u8, u8, u8),
) -> Option<HalfBlockGrid> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || cols < 8 || rows < 4 {
        return None;
    }
    let tw = cols as u32;
    let th = (rows as u32) * 2;
    if let Some(rgba) = generate_preset_wallpaper_rgba(trimmed, tw, th) {
        return Some(blend_wallpaper_rgba_to_halfblock(&rgba, cols, rows, opacity, bg_rgb));
    }
    let path = crate::config::expand_tilde(trimmed);
    if !path.is_file() || !is_decodable_image_path(&path) {
        return None;
    }
    decode_image_to_wallpaper(&path, cols, rows, opacity, bg_rgb).ok()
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
            ImagePickerTarget::Wallpaper => "选择 Qcin 粒子壁纸图片",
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

/// Build chunked Kitty Graphics APC sequence (`f=100` native PNG) sized to `(cols, rows)`.
pub fn build_kitty_png_sequence(png_bytes: &[u8], image_id: u32, cols: u16, rows: u16) -> String {
    let encoded = base64_encode(png_bytes);
    let bytes = encoded.as_bytes();
    let chunk_size = 4096usize;
    let mut out = String::with_capacity(bytes.len() + 256);

    if bytes.is_empty() {
        return out;
    }

    let total_chunks = bytes.len().div_ceil(chunk_size);
    for (idx, chunk) in bytes.chunks(chunk_size).enumerate() {
        let more = if idx + 1 < total_chunks { 1 } else { 0 };
        let payload = std::str::from_utf8(chunk).unwrap_or("");
        if idx == 0 {
            out.push_str(&format!(
                "\x1b_Ga=T,f=100,i={image_id},c={cols},r={rows},q=2,m={more};{payload}\x1b\\"
            ));
        } else {
            out.push_str(&format!("\x1b_Gm={more};{payload}\x1b\\"));
        }
    }
    out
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
    })
}

fn sprite_to_halfblock(rows: &[&str], palette: &[(char, (u8, u8, u8))]) -> HalfBlockGrid {
    let px_h = rows.len();
    let px_w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    let grid_h = px_h.div_ceil(2) as u16;
    let grid_w = px_w as u16;
    let lookup = |ch: char| -> Option<(u8, u8, u8)> {
        palette.iter().find(|(k, _)| *k == ch).map(|(_, rgb)| *rgb)
    };
    let char_at = |r: usize, c: usize| -> char {
        rows.get(r)
            .and_then(|s| s.chars().nth(c))
            .unwrap_or('.')
    };

    let mut cells = Vec::with_capacity((grid_w as usize) * (grid_h as usize));
    for gr in 0..grid_h as usize {
        let ty = gr * 2;
        let by = ty + 1;
        for gc in 0..grid_w as usize {
            let top = lookup(char_at(ty, gc));
            let bot = if by < px_h {
                lookup(char_at(by, gc))
            } else {
                None
            };
            cells.push((top, bot));
        }
    }

    HalfBlockGrid {
        width: grid_w,
        height: grid_h,
        cells,
    }
}

/// Built-in compact pixel-art DIY presets (`preset:cat`, `preset:crab`, `preset:bolt`).
pub fn preset_halfblock_grid(preset: &str) -> Option<HalfBlockGrid> {
    match preset.trim().to_ascii_lowercase().as_str() {
        "preset:cat" => {
            const SPRITE: &[&str] = &[
                "..BB..........BB..",
                ".BPBB........BBPB.",
                ".BPPBBBBBBBBBBPPB.",
                ".BBBBBBBBBBBBBBBB.",
                ".BBBBCCBBBBCCBBBB.",
                ".BBBBCCBBBBCCBBBB.",
                "BBBBBBBBPPBBBBBBBB",
                ".BBWWBBBBBBBBWWBB.",
                "..BBBBBBBBBBBBBB..",
                "...BBBBBWWBBBBB...",
            ];
            let pal = [
                ('B', (42, 48, 72)),
                ('P', (255, 118, 182)),
                ('C', (56, 217, 255)),
                ('W', (148, 198, 255)),
            ];
            Some(sprite_to_halfblock(SPRITE, &pal))
        }
        "preset:crab" => {
            const SPRITE: &[&str] = &[
                "..CC..........CC..",
                ".CCCC..OOOO..CCCC.",
                ".CC..OOOOOOOO..CC.",
                "..OOOOOOOOOOOOOO..",
                "..OOOWBOOOOBWOOO..",
                "..OOHHHHHHHHHHOO..",
                "...OOOOOOOOOOOO...",
                "..OO..OOOOOO..OO..",
                ".OO...OO..OO...OO.",
                "OO...OO....OO...OO",
            ];
            let pal = [
                ('O', (244, 102, 35)),
                ('C', (214, 68, 22)),
                ('H', (255, 152, 92)),
                ('W', (248, 250, 255)),
                ('B', (14, 16, 24)),
            ];
            Some(sprite_to_halfblock(SPRITE, &pal))
        }
        "preset:bolt" => {
            const SPRITE: &[&str] = &[
                "........CCCC......",
                ".......CCCCV......",
                "......CCWWVV......",
                ".....CCWWVV.......",
                "...CCCWWWWCCCCCV..",
                "..CCCCCCCCCCWWVV..",
                "........VVWWCC....",
                ".......VVWWC......",
                "......VVCC........",
                ".....VVC..........",
            ];
            let pal = [
                ('C', (56, 217, 255)),
                ('V', (186, 130, 255)),
                ('W', (240, 248, 255)),
            ];
            Some(sprite_to_halfblock(SPRITE, &pal))
        }
        _ => None,
    }
}

pub fn load_banner(
    spec: &str,
    max_cols: u16,
    max_rows: u16,
    kitty_supported: bool,
) -> RenderedBanner {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return RenderedBanner::None;
    }
    if let Some(grid) = preset_halfblock_grid(trimmed) {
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
    match decode_image_to_halfblock(&path, max_cols, max_rows) {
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
        assert!(seq.starts_with("\x1b_Ga=T,f=100,i=9042,c=60,r=20,q=2,m=0;"));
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
        for p in ["preset:cat", "preset:crab", "preset:bolt"] {
            let g = preset_halfblock_grid(p).expect("preset grid");
            assert!(g.width >= 16 && g.height >= 4);
            assert_eq!(g.cells.len(), (g.width as usize) * (g.height as usize));
            assert!(matches!(
                load_banner(p, 40, 8, false),
                RenderedBanner::HalfBlock(_)
            ));
        }
        assert_eq!(load_banner("", 40, 8, false), RenderedBanner::None);

        let tmp = std::env::temp_dir().join(format!("qcin-hb-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let img_path = tmp.join("tiny.png");
        let img = image::RgbaImage::from_fn(4, 4, |x, y| {
            if (x + y) % 2 == 0 {
                image::Rgba([255, 0, 128, 255])
            } else {
                image::Rgba([0, 200, 255, 255])
            }
        });
        img.save(&img_path).unwrap();
        let hb = decode_image_to_halfblock(&img_path, 20, 6).expect("decode halfblock");
        assert!(hb.width >= 1 && hb.height >= 1);
        let kitty = load_kitty_image_sequence(&img_path, 9043, 20, 6).expect("kitty seq");
        assert!(kitty.starts_with("\x1b_Ga=T,f=100,i=9043,"));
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
        let bg = (16u8, 18u8, 26u8);
        for preset in ["preset:nebula", "preset:wave", "preset:sakura"] {
            let grid = load_wallpaper(preset, 40, 14, 60, bg).expect("preset wallpaper grid");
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
        assert!(load_wallpaper("", 40, 14, 60, bg).is_none());
        assert!(load_wallpaper("preset:nebula", 4, 2, 60, bg).is_none());

        // Synthetic wide PNG -> cover-crop, blend toward bg based on opacity, preserve transparency
        let tmp = std::env::temp_dir().join(format!("qcin-wp-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let wide_path = tmp.join("wide.png");
        let wide = image::RgbaImage::from_fn(200, 20, |x, _| {
            image::Rgba([(x % 255) as u8, 220, 255, 255])
        });
        wide.save(&wide_path).unwrap();

        let low = load_wallpaper(&wide_path.to_string_lossy(), 24, 12, 25, bg)
            .expect("low opacity wp");
        let high = load_wallpaper(&wide_path.to_string_lossy(), 24, 12, 95, bg)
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
            Some(tall_path.clone())
        );
        assert_eq!(
            parse_picker_stdout(&format!("{}\n", tmp.join("nonexistent.png").display())),
            None
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
