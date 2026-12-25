use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

pub const KITTY_PREVIEW_IMAGE_ID: u32 = 9042;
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
        if !cleaned.to_ascii_lowercase().ends_with(".png") {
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
    let dimensions = read_png_dimensions_from_file(&path);
    Some(MediaCandidate {
        path,
        name,
        dimensions,
        size_bytes: meta.len(),
        modified_at,
        source,
    })
}

fn scan_pngs_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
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
            scan_pngs_recursive(&p, depth - 1, out);
        } else if name_s.to_ascii_lowercase().ends_with(".png") {
            out.push(p);
        }
    }
}

/// Discover PNG images from PTY output references, active session directory, and Qcin's screenshot cache.
pub fn discover_media_candidates(session_dir: &Path, screen_text: &str) -> Vec<MediaCandidate> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut items: Vec<MediaCandidate> = Vec::new();

    // 1. Referenced directly in Agent terminal output
    for p in extract_png_paths_from_text(screen_text, session_dir) {
        if seen.insert(p.clone()) {
            if let Some(c) = make_candidate(p, "终端引用") {
                items.push(c);
            }
        }
    }

    // 2. Latest Qcin desktop capture if present
    let shot_path = std::env::temp_dir().join("qcin-preview.png");
    if shot_path.is_file() {
        let abs = fs::canonicalize(&shot_path).unwrap_or(shot_path);
        if seen.insert(abs.clone()) {
            if let Some(c) = make_candidate(abs, "桌面截图") {
                items.push(c);
            }
        }
    }

    // 3. PNG files in the active session directory (depth <= 3)
    if session_dir.is_dir() {
        let mut found = Vec::new();
        scan_pngs_recursive(session_dir, 3, &mut found);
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

        // Large payload splits into multiple m=1 chunks ending with m=0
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
        // Zero dims must safely clamp to >= (4, 2)
        assert!(seq.contains("c=4,r=2"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
