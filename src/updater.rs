use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const REPO_URL: &str = env!("CARGO_PKG_REPOSITORY");
const CHECK_INTERVAL_SECS: u64 = 24 * 3600;
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

fn repo_slug() -> &'static str {
    let stripped = REPO_URL
        .strip_prefix("https://github.com/")
        .or_else(|| REPO_URL.strip_prefix("http://github.com/"))
        .unwrap_or("KFCheems/Qcin");
    stripped.trim_end_matches('/')
}

fn api_latest_release_url() -> String {
    format!("https://api.github.com/repos/{}/releases/latest", repo_slug())
}

fn releases_page_url() -> String {
    format!("{}/releases/latest", REPO_URL.trim_end_matches('/'))
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct LatestRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct UpdateCheckCache {
    #[serde(default)]
    checked_at: u64,
    #[serde(default)]
    latest_tag: String,
    #[serde(default)]
    last_seen_version: Option<String>,
}

fn load_update_cache(cache_path: &Path) -> UpdateCheckCache {
    fs::read_to_string(cache_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<UpdateCheckCache>(&raw).ok())
        .unwrap_or_default()
}

fn save_update_cache(cache_path: &Path, cache: &UpdateCheckCache) {
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = fs::write(cache_path, json);
    }
}

pub fn read_last_seen_version(cache_path: &Path) -> Option<String> {
    load_update_cache(cache_path)
        .last_seen_version
        .map(|v| v.trim().trim_start_matches(['v', 'V']).to_string())
        .filter(|v| !v.is_empty())
}

pub fn mark_version_seen(cache_path: &Path, version: &str) {
    let mut cache = load_update_cache(cache_path);
    cache.last_seen_version = Some(version.trim().trim_start_matches(['v', 'V']).to_string());
    save_update_cache(cache_path, &cache);
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

pub fn platform_asset_name() -> Option<&'static str> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Some("qcin-windows-x86_64.zip")
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some("qcin-linux-x86_64.tar.gz")
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        Some("qcin-macos-arm64.tar.gz")
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
    )))]
    {
        None
    }
}

pub fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        let file_base = file.rsplit(['/', '\\']).next().unwrap_or(file);
        if (file == asset_name || file_base == asset_name)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Pure-Rust FIPS 180-4 SHA-256 hex digest (zero external crypto crates).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.as_chunks::<64>().0 {
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(hex, "{word:08x}");
    }
    hex
}

fn old_binary_path(exe: &Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

#[cfg(unix)]
fn new_binary_path(exe: &Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".new");
    PathBuf::from(os)
}

/// Silently removes leftover `<exe>.old` created during a previous Windows hot-swap update.
pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_binary_path(&exe);
        if old.exists() {
            let _ = fs::remove_file(&old);
        }
    }
}

/// Atomically replaces `current_exe` with `new_bin`.
/// - Unix: copies to `<exe>.new`, sets 0755, and atomically `rename()`s over `<exe>`.
/// - Windows: renames the running `<exe>` to `<exe>.old` (permitted by Windows),
///   places `new_bin` at `<exe>`, and rolls back if copying fails.
pub fn replace_current_binary(current_exe: &Path, new_bin: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        let old = old_binary_path(current_exe);
        if old.exists() {
            let _ = fs::remove_file(&old);
        }
        fs::rename(current_exe, &old)?;
        if let Err(e) = fs::copy(new_bin, current_exe) {
            let _ = fs::rename(&old, current_exe);
            return Err(e);
        }
        Ok(())
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let staged = new_binary_path(current_exe);
        fs::copy(new_bin, &staged)?;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))?;
        if let Err(e) = fs::rename(&staged, current_exe) {
            let _ = fs::remove_file(&staged);
            return Err(e);
        }
        Ok(())
    }
}

fn build_http_agent(timeout_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(&format!("qcin/{CURRENT_VERSION}"))
        .build()
}

fn fetch_latest_release(timeout_secs: u64) -> Result<LatestRelease, String> {
    let agent = build_http_agent(timeout_secs);
    let url = api_latest_release_url();
    let resp = agent
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("无法连接 GitHub Releases API: {e}"))?;
    resp.into_json::<LatestRelease>()
        .map_err(|e| format!("解析 Release 元数据失败: {e}"))
}

fn download_bytes(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("下载失败 ({url}): {e}"))?;
    let mut buf = Vec::new();
    resp.into_reader()
        .take(32 * 1024 * 1024) // hard safety cap: 32 MiB
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取下载流失败: {e}"))?;
    Ok(buf)
}

fn extract_archive(archive_path: &Path, dest_dir: &Path, is_zip: bool) -> Result<(), String> {
    if is_zip {
        // Windows 10 1803+ / Windows 11 ship bsdtar (`tar.exe`) that natively extracts .zip.
        let tar_ok = Command::new("tar")
            .args(["-xf"])
            .arg(archive_path)
            .arg("-C")
            .arg(dest_dir)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if tar_ok {
            return Ok(());
        }
        let ps_cmd = format!(
            "Expand-Archive -Force -LiteralPath '{}' -DestinationPath '{}'",
            archive_path.display().to_string().replace('\'', "''"),
            dest_dir.display().to_string().replace('\'', "''"),
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_cmd])
            .status()
            .map_err(|e| format!("解压 .zip 失败: {e}"))?;
        if !status.success() {
            return Err("Expand-Archive 解压 .zip 返回非零退出码".to_string());
        }
        Ok(())
    } else {
        let status = Command::new("tar")
            .args(["-xzf"])
            .arg(archive_path)
            .arg("-C")
            .arg(dest_dir)
            .status()
            .map_err(|e| format!("调用 tar 解压失败: {e}"))?;
        if !status.success() {
            return Err("tar 解压 .tar.gz 返回非零退出码".to_string());
        }
        Ok(())
    }
}

fn find_extracted_binary(dir: &Path) -> Option<PathBuf> {
    let bin_name = if cfg!(windows) { "qcin.exe" } else { "qcin" };
    let direct = dir.join(bin_name);
    if direct.is_file() {
        return Some(direct);
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(found) = find_extracted_binary(&p) {
                    return Some(found);
                }
            }
        }
    }
    None
}

pub fn run_cli_update(check_only: bool, force: bool) -> io::Result<()> {
    println!("当前版本: v{CURRENT_VERSION}");
    println!("正在检查 {} 最新版本...", repo_slug());

    let release = match fetch_latest_release(15) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("检查更新失败: {e}");
            return Err(io::Error::other(e));
        }
    };

    let fallback_url = releases_page_url();
    let release_url = if release.html_url.is_empty() {
        fallback_url.as_str()
    } else {
        release.html_url.as_str()
    };
    let newer = is_newer_version(CURRENT_VERSION, &release.tag_name);

    if check_only {
        if newer {
            println!("发现新版本: {} ({release_url})", release.tag_name);
            println!("运行 `qcin update` 即可自动升级。");
        } else {
            println!("已是最新版本 ({})。", release.tag_name);
        }
        return Ok(());
    }

    if !newer && !force {
        println!(
            "已是最新版本 ({})。如需强制重装，请运行 `qcin update --force`。",
            release.tag_name
        );
        return Ok(());
    }

    let Some(asset_name) = platform_asset_name() else {
        let msg = format!(
            "当前系统架构暂无预编译包，请前往 {release_url} 手动下载或通过 cargo install 构建。"
        );
        eprintln!("{msg}");
        return Err(io::Error::other(msg));
    };

    let Some(asset) = release.assets.iter().find(|a| a.name == asset_name) else {
        let msg = format!(
            "Release {} 中未找到 {asset_name}，请前往 {release_url}。",
            release.tag_name
        );
        eprintln!("{msg}");
        return Err(io::Error::other(msg));
    };

    println!("正在下载 {} ({})...", release.tag_name, asset.name);
    let agent = build_http_agent(60);
    let archive_bytes =
        download_bytes(&agent, &asset.browser_download_url).map_err(io::Error::other)?;

    if let Some(sums_asset) = release.assets.iter().find(|a| a.name == "SHA256SUMS.txt") {
        let sums_bytes =
            download_bytes(&agent, &sums_asset.browser_download_url).map_err(io::Error::other)?;
        let sums_text = String::from_utf8_lossy(&sums_bytes);
        if let Some(expected) = parse_sha256sums(&sums_text, &asset.name) {
            let actual = sha256_hex(&archive_bytes);
            if actual != expected {
                let msg = format!(
                    "SHA-256 校验失败！期望 {expected}，实际 {actual}，已中止安装。"
                );
                eprintln!("{msg}");
                return Err(io::Error::other(msg));
            }
            println!("SHA-256 校验通过 ({}...)", &actual[..12]);
        }
    }

    let tmp_dir = std::env::temp_dir().join(format!(
        "qcin-update-{}-{}",
        std::process::id(),
        unix_now()
    ));
    fs::create_dir_all(&tmp_dir)?;
    let archive_path = tmp_dir.join(&asset.name);
    fs::write(&archive_path, &archive_bytes)?;

    let extract_res = extract_archive(&archive_path, &tmp_dir, asset.name.ends_with(".zip"));
    if let Err(e) = extract_res {
        let _ = fs::remove_dir_all(&tmp_dir);
        eprintln!("{e}");
        return Err(io::Error::other(e));
    }

    let Some(new_bin) = find_extracted_binary(&tmp_dir) else {
        let _ = fs::remove_dir_all(&tmp_dir);
        let msg = "压缩包内未找到 qcin 可执行文件".to_string();
        eprintln!("{msg}");
        return Err(io::Error::other(msg));
    };

    let current_exe = std::env::current_exe().and_then(fs::canonicalize)?;
    let replace_res = replace_current_binary(&current_exe, &new_bin);
    let _ = fs::remove_dir_all(&tmp_dir);

    match replace_res {
        Ok(()) => {
            println!(
                "升级完成！v{CURRENT_VERSION} -> {} ({})",
                release.tag_name,
                current_exe.display()
            );
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            let hint = if cfg!(windows) {
                "权限不足：若安装在 Program Files，请以管理员身份运行终端后再执行 `qcin update`，或直接下载新版 setup.exe 覆盖安装。"
            } else {
                "权限不足：当前二进制位于系统目录，请使用 `sudo qcin update` 或下载新版 .deb/.rpm/.pkg 安装。"
            };
            eprintln!("{hint} ({e})");
            Err(e)
        }
        Err(e) => {
            eprintln!("替换可执行文件失败: {e}");
            Err(e)
        }
    }
}

/// Non-blocking in-TUI self-update triggered from Command Palette (`Alt+P`).
pub fn spawn_background_self_update() -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = (|| -> Result<String, String> {
            let release = fetch_latest_release(15)?;
            if !is_newer_version(CURRENT_VERSION, &release.tag_name) {
                return Ok(format!("已是最新版本 ({})", release.tag_name));
            }
            let asset_name = platform_asset_name()
                .ok_or_else(|| "当前架构暂无预编译包".to_string())?;
            let asset = release
                .assets
                .iter()
                .find(|a| a.name == asset_name)
                .ok_or_else(|| format!("Release {} 中未找到 {asset_name}", release.tag_name))?;
            let agent = build_http_agent(60);
            let archive_bytes = download_bytes(&agent, &asset.browser_download_url)?;
            if let Some(sums_asset) = release.assets.iter().find(|a| a.name == "SHA256SUMS.txt") {
                let sums_bytes = download_bytes(&agent, &sums_asset.browser_download_url)?;
                let sums_text = String::from_utf8_lossy(&sums_bytes);
                if let Some(expected) = parse_sha256sums(&sums_text, &asset.name) {
                    let actual = sha256_hex(&archive_bytes);
                    if actual != expected {
                        return Err("SHA-256 校验失败，已中止更新".to_string());
                    }
                }
            }
            let tmp_dir = std::env::temp_dir().join(format!(
                "qcin-selfupd-{}-{}",
                std::process::id(),
                unix_now()
            ));
            fs::create_dir_all(&tmp_dir).map_err(|e| format!("创建临时目录失败: {e}"))?;
            let archive_path = tmp_dir.join(&asset.name);
            fs::write(&archive_path, &archive_bytes)
                .map_err(|e| format!("写入安装包失败: {e}"))?;
            if let Err(e) =
                extract_archive(&archive_path, &tmp_dir, asset.name.ends_with(".zip"))
            {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err(e);
            }
            let Some(new_bin) = find_extracted_binary(&tmp_dir) else {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err("压缩包内未找到可执行文件".to_string());
            };
            let current_exe = std::env::current_exe()
                .and_then(fs::canonicalize)
                .map_err(|e| format!("无法定位当前程序: {e}"))?;
            let rep = replace_current_binary(&current_exe, &new_bin);
            let _ = fs::remove_dir_all(&tmp_dir);
            rep.map_err(|e| format!("替换失败: {e}"))?;
            Ok(format!(
                "✓ 已自动更新至 {}，重启 Qcin 即生效",
                release.tag_name
            ))
        })();
        let _ = tx.send(res);
    });
    rx
}

/// Install the currently running binary into the standard per-user bin directory and configure PATH.
pub fn run_cli_install() -> io::Result<()> {
    let current_exe = std::env::current_exe().and_then(fs::canonicalize)?;
    #[cfg(windows)]
    let install_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Programs")
        .join("Qcin");
    #[cfg(not(windows))]
    let install_dir = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".local")
        .join("bin");

    fs::create_dir_all(&install_dir)?;
    let bin_name = if cfg!(windows) { "qcin.exe" } else { "qcin" };
    let target = install_dir.join(bin_name);
    if current_exe != target {
        if target.exists() {
            replace_current_binary(&target, &current_exe)?;
        } else {
            fs::copy(&current_exe, &target)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
            }
        }
    }

    #[cfg(unix)]
    {
        let dir_str = install_dir.to_string_lossy();
        let path_env = std::env::var("PATH").unwrap_or_default();
        if !path_env.split(':').any(|p| p == dir_str.as_ref()) {
            let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
            let export_line = format!("\nexport PATH=\"{dir_str}:$PATH\"\n");
            for rc in [".zshrc", ".bashrc", ".profile"] {
                let rc_path = home.join(rc);
                if rc_path.exists() {
                    let existing = fs::read_to_string(&rc_path).unwrap_or_default();
                    if !existing.contains(dir_str.as_ref()) {
                        let _ = fs::OpenOptions::new()
                            .append(true)
                            .open(&rc_path)
                            .and_then(|mut f| {
                                use std::io::Write;
                                f.write_all(export_line.as_bytes())
                            });
                        println!("已自动写入 PATH 到 {}", rc_path.display());
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        let dir_escaped = install_dir.to_string_lossy().replace('\'', "''");
        let ps = format!(
            "$d='{dir_escaped}'; $p=[Environment]::GetEnvironmentVariable('Path','User'); \
             $arr=if($p){{$p.Split(';', [StringSplitOptions]::RemoveEmptyEntries)}}else{{@()}}; \
             if($arr -notcontains $d){{ $np=if($p){{\"$p;$d\"}}else{{$d}}; \
             [Environment]::SetEnvironmentVariable('Path',$np,'User'); Write-Output 'ADDED' }}"
        );
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output()
        {
            if String::from_utf8_lossy(&out.stdout).contains("ADDED") {
                println!("已自动添加到用户 PATH: {}", install_dir.display());
            }
        }
    }

    println!("已安装 Qcin v{CURRENT_VERSION} -> {}", target.display());
    println!("后续只需运行 `qcin up`（或 `qcin u`）即可一键自动更新。");
    Ok(())
}

/// Spawns a non-blocking, 24h-cached background check for newer Qcin releases.
/// Never blocks TUI startup and silently ignores offline/network errors.
pub fn spawn_background_update_check(cache_path: PathBuf) -> Receiver<Option<String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let now = unix_now();
        let mut cache = load_update_cache(&cache_path);
        if cache.checked_at > 0 && now.saturating_sub(cache.checked_at) < CHECK_INTERVAL_SECS {
            let msg = if is_newer_version(CURRENT_VERSION, &cache.latest_tag) {
                Some(cache.latest_tag)
            } else {
                None
            };
            let _ = tx.send(msg);
            return;
        }

        let latest_tag = match fetch_latest_release(4) {
            Ok(rel) => rel.tag_name,
            Err(_) => {
                let _ = tx.send(None);
                return;
            }
        };

        cache.checked_at = now;
        cache.latest_tag = latest_tag.clone();
        save_update_cache(&cache_path, &cache);

        let msg = if is_newer_version(CURRENT_VERSION, &latest_tag) {
            Some(latest_tag)
        } else {
            None
        };
        let _ = tx.send(msg);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn semver_comparison_and_sha256sums_parsing() {
        assert!(is_newer_version("0.5.1", "v0.5.2"));
        assert!(is_newer_version("0.5.1", "0.6.0"));
        assert!(is_newer_version("0.5.1", "v1.0.0"));
        assert!(!is_newer_version("0.5.2", "v0.5.2"));
        assert!(!is_newer_version("0.5.2", "v0.5.1"));

        let sums = "\
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  qcin-windows-x86_64.zip\n\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *dist/qcin-linux-x86_64.tar.gz\n";
        assert_eq!(
            parse_sha256sums(sums, "qcin-windows-x86_64.zip").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            parse_sha256sums(sums, "qcin-linux-x86_64.tar.gz").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(parse_sha256sums(sums, "missing.zip"), None);
    }

    #[test]
    fn replace_current_binary_atomically_swaps_contents() {
        let dir = std::env::temp_dir().join(format!("qcin-upd-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let target = dir.join("qcin-bin");
        let fresh = dir.join("qcin-fresh");
        fs::write(&target, b"old-version").unwrap();
        fs::write(&fresh, b"new-version").unwrap();

        replace_current_binary(&target, &fresh).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-version");
        #[cfg(unix)]
        assert!(!new_binary_path(&target).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mark_version_seen_preserves_update_cache_fields() {
        let path = std::env::temp_dir().join(format!(
            "qcin-update-cache-test-{}.json",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        let initial = UpdateCheckCache {
            checked_at: 123456,
            latest_tag: "v9.9.9".to_string(),
            last_seen_version: None,
        };
        save_update_cache(&path, &initial);
        assert_eq!(read_last_seen_version(&path), None);

        mark_version_seen(&path, "v0.5.13");
        assert_eq!(read_last_seen_version(&path).as_deref(), Some("0.5.13"));

        let reloaded = load_update_cache(&path);
        assert_eq!(reloaded.checked_at, 123456);
        assert_eq!(reloaded.latest_tag, "v9.9.9");
        assert_eq!(reloaded.last_seen_version.as_deref(), Some("0.5.13"));
        let _ = fs::remove_file(&path);
    }
}
