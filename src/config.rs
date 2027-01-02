use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub modified: SystemTime,
    pub len: u64,
}

pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    Some(FileStamp {
        modified,
        len: meta.len(),
    })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PromptMode {
    #[default]
    Arg,
    Paste,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessConfig {
    pub cmd: String,
    #[serde(default)]
    pub extra_args: Vec<String>,
    #[serde(default)]
    pub resume_args: Vec<String>,
    #[serde(default)]
    pub prompt_mode: PromptMode,
    #[serde(default)]
    pub config_source: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NamingMode {
    #[default]
    Inherit,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamingConfig {
    #[serde(default)]
    pub mode: NamingMode,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub custom_base_url: String,
    #[serde(default)]
    pub custom_model: String,
    #[serde(default)]
    pub custom_api_key: String,
    #[serde(default)]
    pub custom_api_key_env: String,
}

fn default_timeout_ms() -> u64 {
    8000
}

impl Default for NamingConfig {
    fn default() -> Self {
        Self {
            mode: NamingMode::Inherit,
            timeout_ms: default_timeout_ms(),
            custom_base_url: String::new(),
            custom_model: String::new(),
            custom_api_key: String::new(),
            custom_api_key_env: String::new(),
        }
    }
}

pub const THEME_IDS: [&str; 10] = [
    "vivid",
    "tokyo",
    "catppuccin",
    "gruvbox",
    "solarized",
    "cyberpunk",
    "matrix",
    "sakura",
    "nord",
    "monochrome",
];

pub const BANNER_PRESETS: [&str; 6] = [
    "",
    "preset:qcin",
    "preset:portal",
    "preset:bolt",
    "preset:crab",
    "preset:cat",
];

pub const WALLPAPER_PRESETS: [&str; 6] = [
    "",
    "preset:aurora",
    "preset:nebula",
    "preset:sunset",
    "preset:sakura",
    "preset:topo",
];

pub fn next_banner_preset(current: &str) -> &'static str {
    let cur = current.trim().to_ascii_lowercase();
    let pos = BANNER_PRESETS.iter().position(|&p| p == cur).unwrap_or(0);
    BANNER_PRESETS[(pos + 1) % BANNER_PRESETS.len()]
}

pub fn prev_banner_preset(current: &str) -> &'static str {
    let cur = current.trim().to_ascii_lowercase();
    let pos = BANNER_PRESETS.iter().position(|&p| p == cur).unwrap_or(0);
    BANNER_PRESETS[(pos + BANNER_PRESETS.len() - 1) % BANNER_PRESETS.len()]
}

fn canonical_wallpaper_preset_key(current: &str) -> String {
    let cur = current.trim().to_ascii_lowercase();
    if cur == "preset:wave" {
        "preset:topo".to_string()
    } else {
        cur
    }
}

pub fn next_wallpaper_preset(current: &str) -> &'static str {
    let cur = canonical_wallpaper_preset_key(current);
    let pos = WALLPAPER_PRESETS.iter().position(|&p| p == cur).unwrap_or(0);
    WALLPAPER_PRESETS[(pos + 1) % WALLPAPER_PRESETS.len()]
}

pub fn prev_wallpaper_preset(current: &str) -> &'static str {
    let cur = canonical_wallpaper_preset_key(current);
    let pos = WALLPAPER_PRESETS.iter().position(|&p| p == cur).unwrap_or(0);
    WALLPAPER_PRESETS[(pos + WALLPAPER_PRESETS.len() - 1) % WALLPAPER_PRESETS.len()]
}

pub fn next_wallpaper_opacity(current: u8) -> u8 {
    const STEPS: [u8; 4] = [35, 55, 75, 90];
    STEPS.iter().copied().find(|&s| s > current).unwrap_or(STEPS[0])
}

pub fn normalize_theme_id(name: &str) -> &'static str {
    match name.trim().to_ascii_lowercase().as_str() {
        "tokyo" | "tokyo-night" | "tokyonight" => "tokyo",
        "catppuccin" | "mocha" | "catppuccin-mocha" => "catppuccin",
        "gruvbox" | "gruvbox-dark" => "gruvbox",
        "solarized" | "solarized-light" | "light" => "solarized",
        "cyberpunk" | "cyber" | "2077" | "neon" => "cyberpunk",
        "matrix" | "hacker" | "green" | "crt" => "matrix",
        "sakura" | "cherry" | "blossom" | "pink" => "sakura",
        "nord" | "nordic" | "frost" => "nord",
        "monochrome" | "mono" | "zen" | "minimal" | "opencode" => "monochrome",
        _ => "vivid",
    }
}

pub fn parse_hex_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let s = raw.trim().trim_start_matches('#');
    match s.len() {
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            Some((r, g, b))
        }
        3 => {
            let r = u8::from_str_radix(&s[0..1], 16).ok()?;
            let g = u8::from_str_radix(&s[1..2], 16).ok()?;
            let b = u8::from_str_radix(&s[2..3], 16).ok()?;
            Some((r * 17, g * 17, b * 17))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomThemeConfig {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub bg_panel: Option<String>,
    #[serde(default)]
    pub bg_surface: Option<String>,
    #[serde(default)]
    pub bg_header: Option<String>,
    #[serde(default)]
    pub bg_selected: Option<String>,
    #[serde(default)]
    pub border_dim: Option<String>,
    #[serde(default)]
    pub border_active: Option<String>,
    #[serde(default)]
    pub accent_cyan: Option<String>,
    #[serde(default)]
    pub accent_violet: Option<String>,
    #[serde(default)]
    pub accent_pink: Option<String>,
    #[serde(default)]
    pub status_working: Option<String>,
    #[serde(default)]
    pub status_blocked: Option<String>,
    #[serde(default)]
    pub status_idle: Option<String>,
    #[serde(default)]
    pub status_dormant: Option<String>,
    #[serde(default)]
    pub text_main: Option<String>,
    #[serde(default)]
    pub text_muted: Option<String>,
}

pub fn load_custom_themes_from_dir(dir: &Path) -> BTreeMap<String, CustomThemeConfig> {
    let mut map = BTreeMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return map;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let id = stem.trim().to_ascii_lowercase();
        if id.is_empty() {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(theme_cfg) = toml::from_str::<CustomThemeConfig>(&raw) {
                map.insert(id, theme_cfg);
            }
        }
    }
    map
}

pub fn themes_dir_stamp(dir: &Path) -> Option<u64> {
    let entries = fs::read_dir(dir).ok()?;
    let mut items: Vec<(String, u64, u64)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let meta = fs::metadata(&path).ok();
        let len = meta.as_ref().map(fs::Metadata::len).unwrap_or(0);
        let mtime = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        items.push((name, len, mtime));
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hash: u64 = 0xcbf29ce484222325;
    for (name, len, mtime) in items {
        for b in name.bytes() {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= len;
        hash = hash.wrapping_mul(0x100000001b3);
        hash ^= mtime;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    Some(hash)
}

pub fn all_theme_ids(custom: &BTreeMap<String, CustomThemeConfig>) -> Vec<String> {
    let mut ids: Vec<String> = THEME_IDS.iter().map(|s| (*s).to_string()).collect();
    for key in custom.keys() {
        let lower = key.trim().to_ascii_lowercase();
        if !lower.is_empty() && !ids.iter().any(|existing| existing == &lower) {
            ids.push(lower);
        }
    }
    ids
}

pub fn cycle_theme_id(
    current: &str,
    custom: &BTreeMap<String, CustomThemeConfig>,
    forward: bool,
) -> String {
    let ids = all_theme_ids(custom);
    if ids.is_empty() {
        return "vivid".to_string();
    }
    let cur_raw = current.trim().to_ascii_lowercase();
    let pos = ids
        .iter()
        .position(|t| t == &cur_raw)
        .or_else(|| {
            let norm = normalize_theme_id(&cur_raw);
            ids.iter().position(|t| t == norm)
        })
        .unwrap_or(0);
    let next = if forward {
        (pos + 1) % ids.len()
    } else {
        (pos + ids.len() - 1) % ids.len()
    };
    ids[next].clone()
}

pub fn create_diy_theme_template(name: &str) -> Result<(String, PathBuf), String> {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace()) && !slug.is_empty() && !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    let id = slug.trim_matches('-').to_string();
    let id = if id.is_empty() {
        "my-diy".to_string()
    } else {
        id
    };

    let dir = QcinConfig::themes_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("创建主题目录失败: {e}"))?;
    let path = dir.join(format!("{id}.toml"));
    if !path.exists() {
        let template = format!(
            r##"# Qcin DIY Theme — 保存后 1 秒内自动热重载生效
# 支持任意 #RRGGBB 或 #RGB 十六进制色值；未填写的字段自动继承 base 预设。
# 可选 base: vivid | tokyo | catppuccin | gruvbox | solarized | cyberpunk | matrix | sakura | nord | monochrome

name = "DIY · {id}"
base = "cyberpunk"

bg_panel = "#0f101a"
bg_surface = "#181a2c"
bg_header = "#141626"
bg_selected = "#282c48"
border_dim = "#3d4266"
border_active = "#00f5d4"

accent_cyan = "#00f5d4"
accent_violet = "#9b5de5"
accent_pink = "#f15bb5"

status_working = "#00f59b"
status_blocked = "#fee440"
status_idle = "#00bbf9"
status_dormant = "#6b7094"

text_main = "#f0f4ff"
text_muted = "#8b92b8"
"##
        );
        fs::write(&path, template).map_err(|e| format!("写入主题模板失败: {e}"))?;
    }
    Ok((id, path))
}

#[cfg(test)]
pub fn next_theme_id(current: &str) -> &'static str {
    let cur = normalize_theme_id(current);
    let pos = THEME_IDS.iter().position(|&t| t == cur).unwrap_or(0);
    THEME_IDS[(pos + 1) % THEME_IDS.len()]
}

#[cfg(test)]
pub fn prev_theme_id(current: &str) -> &'static str {
    let cur = normalize_theme_id(current);
    let pos = THEME_IDS.iter().position(|&t| t == cur).unwrap_or(0);
    THEME_IDS[(pos + THEME_IDS.len() - 1) % THEME_IDS.len()]
}

fn default_theme() -> String {
    "vivid".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PromptSnippet {
    pub title: String,
    pub body: String,
}

fn default_banner_height() -> u16 {
    7
}

fn default_wallpaper_opacity() -> u8 {
    60
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QcinConfig {
    #[serde(default = "default_workspace_dir")]
    pub workspace_dir: String,
    #[serde(default = "default_harness")]
    pub default_harness: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub naming: NamingConfig,
    #[serde(default = "default_harnesses")]
    pub harnesses: BTreeMap<String, HarnessConfig>,
    #[serde(default)]
    pub snippets: Vec<PromptSnippet>,
    #[serde(default)]
    pub custom_themes: BTreeMap<String, CustomThemeConfig>,
    #[serde(default)]
    pub banner_image: String,
    #[serde(default = "default_banner_height")]
    pub banner_height: u16,
    #[serde(default)]
    pub wallpaper_image: String,
    #[serde(default = "default_wallpaper_opacity")]
    pub wallpaper_opacity: u8,
    #[serde(default = "default_true")]
    pub desktop_notifications: bool,
}

fn default_workspace_dir() -> String {
    "~/QcinSpace".to_string()
}

fn default_harness() -> String {
    "pi".to_string()
}

fn default_harnesses() -> BTreeMap<String, HarnessConfig> {
    let mut map = BTreeMap::new();
    let pi_cmd = if dirs::home_dir()
        .map(|h| h.join(".local").join("bin").join("pi-pure").exists())
        .unwrap_or(false)
    {
        "pi-pure".to_string()
    } else {
        "pi".to_string()
    };
    map.insert(
        "pi".to_string(),
        HarnessConfig {
            cmd: pi_cmd,
            extra_args: vec![],
            resume_args: vec!["-c".to_string()],
            prompt_mode: PromptMode::Arg,
            config_source: Some("pi".to_string()),
        },
    );
    map.insert(
        "codex".to_string(),
        HarnessConfig {
            cmd: "codex".to_string(),
            extra_args: vec![],
            resume_args: vec!["resume".to_string(), "--last".to_string()],
            prompt_mode: PromptMode::Arg,
            config_source: Some("codex".to_string()),
        },
    );
    map.insert(
        "claude".to_string(),
        HarnessConfig {
            cmd: "claude".to_string(),
            extra_args: vec![],
            resume_args: vec!["-c".to_string()],
            prompt_mode: PromptMode::Arg,
            config_source: Some("claude".to_string()),
        },
    );
    map.insert(
        "opencode".to_string(),
        HarnessConfig {
            cmd: "opencode".to_string(),
            extra_args: vec![],
            resume_args: vec![],
            prompt_mode: PromptMode::Paste,
            config_source: Some("opencode".to_string()),
        },
    );
    map
}

impl Default for QcinConfig {
    fn default() -> Self {
        Self {
            workspace_dir: default_workspace_dir(),
            default_harness: default_harness(),
            theme: default_theme(),
            naming: NamingConfig::default(),
            harnesses: default_harnesses(),
            snippets: Vec::new(),
            custom_themes: BTreeMap::new(),
            banner_image: String::new(),
            banner_height: default_banner_height(),
            wallpaper_image: String::new(),
            wallpaper_opacity: default_wallpaper_opacity(),
            desktop_notifications: true,
        }
    }
}

pub fn builtin_snippets() -> Vec<PromptSnippet> {
    vec![
        PromptSnippet {
            title: "代码审查 (Review Git Diff)".into(),
            body: "请对当前未提交的 Git 变更做严格代码审查，重点指出潜在 bug、边界风险和性能隐患，给出最小修复建议。".into(),
        },
        PromptSnippet {
            title: "补齐单测 (Add Unit Tests)".into(),
            body: "请为刚才的改动补齐单元测试（覆盖正常路径与异常边界），并运行测试确保 100% 通过且无编译警告。".into(),
        },
        PromptSnippet {
            title: "架构剖析 (Analyze Only)".into(),
            body: "请先梳理当前项目的核心模块依赖与数据流，再给出最小改动方案，暂不修改任何文件。".into(),
        },
        PromptSnippet {
            title: "根因排查 (Root Cause Fix)".into(),
            body: "请定位当前报错的根本原因，给出最小化修复方案并验证编译与测试无警告通过。".into(),
        },
        PromptSnippet {
            title: "提交日志 (Conventional Commit)".into(),
            body: "请基于当前 git diff 总结一份精炼准确的 Conventional Commit 提交信息。".into(),
        },
        PromptSnippet {
            title: "重构瘦身 (Prune & Slim)".into(),
            body: "请检查当前改动是否存在死代码、冗余克隆或过度抽象，做一次无副作用瘦身并复测通过。".into(),
        },
    ]
}

#[derive(Debug, Clone)]
pub struct ResolvedEndpoint {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub source_label: String,
}

impl QcinConfig {
    pub fn effective_snippets(&self) -> Vec<PromptSnippet> {
        let mut out: Vec<PromptSnippet> = self
            .snippets
            .iter()
            .filter(|s| !s.title.trim().is_empty() && !s.body.trim().is_empty())
            .cloned()
            .collect();
        out.extend(builtin_snippets());
        out
    }

    /// Insert or update (by exact trimmed title) a custom prompt snippet.
    pub fn add_custom_snippet(&mut self, title: &str, body: &str) -> bool {
        let t = title.trim();
        let b = body.trim();
        if t.is_empty() || b.is_empty() {
            return false;
        }
        if let Some(existing) = self.snippets.iter_mut().find(|s| s.title.trim() == t) {
            existing.title = t.to_string();
            existing.body = b.to_string();
        } else {
            self.snippets.insert(
                0,
                PromptSnippet {
                    title: t.to_string(),
                    body: b.to_string(),
                },
            );
        }
        true
    }

    /// Remove a user-defined custom snippet (never removes built-in templates).
    pub fn remove_custom_snippet(&mut self, title: &str, body: &str) -> bool {
        if let Some(pos) = self
            .snippets
            .iter()
            .position(|s| s.title == title && s.body == body)
        {
            self.snippets.remove(pos);
            true
        } else {
            false
        }
    }
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".config")
        });
        base.join("qcin").join("config.toml")
    }

    pub fn themes_dir() -> PathBuf {
        Self::config_path()
            .parent()
            .map(|p| p.join("themes"))
            .unwrap_or_else(|| PathBuf::from("themes"))
    }

    pub fn merged_custom_themes(&self) -> BTreeMap<String, CustomThemeConfig> {
        let mut merged: BTreeMap<String, CustomThemeConfig> = self
            .custom_themes
            .iter()
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.clone()))
            .collect();
        for (k, v) in load_custom_themes_from_dir(&Self::themes_dir()) {
            merged.insert(k, v);
        }
        merged
    }

    pub fn state_path() -> PathBuf {
        let base = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".local")
                    .join("state")
            });
        base.join("qcin").join("sessions.json")
    }

    pub fn history_path() -> PathBuf {
        let base = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".local")
                    .join("state")
            });
        base.join("qcin").join("history.json")
    }

    pub fn prompt_queues_path() -> PathBuf {
        let base = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".local")
                    .join("state")
            });
        base.join("qcin").join("prompt_queues.json")
    }

    pub fn layout_path() -> PathBuf {
        let base = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".local")
                    .join("state")
            });
        base.join("qcin").join("layout.json")
    }

    pub fn profiles_path() -> PathBuf {
        let base = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".local")
                    .join("state")
            });
        base.join("qcin").join("profiles.json")
    }

    pub fn try_load_from_path(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("read config: {e}"))?;
        let mut cfg = toml::from_str::<QcinConfig>(&text).map_err(|e| format!("parse toml: {e}"))?;
        let raw_theme = cfg.theme.trim().to_ascii_lowercase();
        let custom = cfg.merged_custom_themes();
        if !custom.contains_key(&raw_theme) {
            cfg.theme = normalize_theme_id(&cfg.theme).to_string();
        } else {
            cfg.theme = raw_theme;
        }
        if cfg.harnesses.is_empty() {
            cfg.harnesses = default_harnesses();
        }
        cfg.wallpaper_opacity = cfg.wallpaper_opacity.clamp(15, 100);
        Ok(cfg)
    }

    pub fn load_or_create() -> Self {
        let path = Self::config_path();
        if let Ok(cfg) = Self::try_load_from_path(&path) {
            return cfg;
        }
        let cfg = Self::default();
        let _ = cfg.save();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| format!("serialize config: {e}"))?;
        fs::write(&path, text).map_err(|e| format!("write config failed: {e}"))
    }

    pub fn resolved_workspace_dir(&self) -> PathBuf {
        expand_tilde(&self.workspace_dir)
    }

    pub fn harness_names(&self) -> Vec<String> {
        self.harnesses.keys().cloned().collect()
    }

    pub fn get_harness(&self, name: &str) -> Option<&HarnessConfig> {
        self.harnesses
            .get(name)
            .or_else(|| self.harnesses.get(&self.default_harness))
            .or_else(|| self.harnesses.values().next())
    }

    pub fn resolve_naming_endpoint(&self, harness_name: &str) -> Option<ResolvedEndpoint> {
        if self.naming.mode == NamingMode::Custom {
            let base_url = self.naming.custom_base_url.trim().to_string();
            let model = self.naming.custom_model.trim().to_string();
            if !base_url.is_empty() && !model.is_empty() {
                let api_key = if !self.naming.custom_api_key.trim().is_empty() {
                    self.naming.custom_api_key.trim().to_string()
                } else if !self.naming.custom_api_key_env.trim().is_empty() {
                    std::env::var(self.naming.custom_api_key_env.trim()).unwrap_or_default()
                } else {
                    String::new()
                };
                return Some(ResolvedEndpoint {
                    base_url,
                    model: model.clone(),
                    api_key,
                    source_label: format!("custom ({})", model),
                });
            }
        }

        let source = self
            .get_harness(harness_name)
            .and_then(|h| h.config_source.as_deref())
            .unwrap_or("pi");

        match source {
            "codex" => resolve_from_codex().or_else(resolve_from_pi),
            "opencode" => resolve_from_opencode()
                .or_else(resolve_from_pi)
                .or_else(resolve_from_codex),
            _ => resolve_from_pi().or_else(resolve_from_codex),
        }
    }
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    }
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        return dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(rest);
    }
    PathBuf::from(trimmed)
}

fn resolve_from_pi() -> Option<ResolvedEndpoint> {
    let home = dirs::home_dir()?;
    let agent_dir = std::env::var("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home.join(".pi").join("agent"));
    let settings_path = agent_dir.join("settings.json");
    let models_path = agent_dir.join("models.json");

    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&settings_path).ok()?).ok()?;
    let models: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&models_path).ok()?).ok()?;

    let default_model = settings.get("defaultModel")?.as_str()?.trim().to_string();
    let default_provider = settings
        .get("defaultProvider")
        .and_then(|v| v.as_str())
        .map(std::string::ToString::to_string);

    let providers = models.get("providers")?.as_object()?;
    let (provider_name, provider_obj) = if let Some(ref dp) = default_provider {
        if let Some(p) = providers.get(dp) {
            (dp.clone(), p)
        } else {
            let (k, v) = providers.iter().next()?;
            (k.clone(), v)
        }
    } else {
        let (k, v) = providers.iter().next()?;
        (k.clone(), v)
    };

    let base_url = provider_obj.get("baseUrl")?.as_str()?.trim().to_string();
    let api_key = provider_obj
        .get("apiKey")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Some(ResolvedEndpoint {
        base_url,
        model: default_model.clone(),
        api_key,
        source_label: format!("inherit:pi ({provider_name}/{default_model})"),
    })
}

fn resolve_from_codex() -> Option<ResolvedEndpoint> {
    let home = dirs::home_dir()?;
    let codex_cfg_path = home.join(".codex").join("config.toml");
    let raw = fs::read_to_string(&codex_cfg_path).ok()?;
    let val: toml::Value = toml::from_str(&raw).ok()?;

    let model = val.get("model")?.as_str()?.trim().to_string();
    let provider_name = val
        .get("model_provider")
        .and_then(|v| v.as_str())
        .unwrap_or("openai");

    let provider_tbl = val
        .get("model_providers")
        .and_then(|v| v.get(provider_name));

    let base_url = provider_tbl
        .and_then(|p| p.get("base_url"))
        .and_then(|v| v.as_str())
        .or_else(|| val.get("openai_base_url").and_then(|v| v.as_str()))?
        .trim()
        .to_string();

    let api_key = provider_tbl
        .and_then(|p| p.get("experimental_bearer_token"))
        .and_then(|v| v.as_str())
        .map(std::string::ToString::to_string)
        .or_else(|| std::env::var("OPENAI_API_KEY").ok())
        .unwrap_or_default();

    Some(ResolvedEndpoint {
        base_url,
        model: model.clone(),
        api_key,
        source_label: format!("inherit:codex ({provider_name}/{model})"),
    })
}

fn resolve_from_opencode() -> Option<ResolvedEndpoint> {
    let path = dirs::home_dir()
        .map(|h| h.join(".config").join("opencode").join("opencode.json"))
        .filter(|p| p.is_file())
        .or_else(|| {
            dirs::config_dir()
                .map(|c| c.join("opencode").join("opencode.json"))
                .filter(|p| p.is_file())
        })?;
    let raw = fs::read_to_string(path).ok()?;
    parse_opencode_endpoint(&raw)
}

pub fn parse_opencode_endpoint(raw: &str) -> Option<ResolvedEndpoint> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let model_str = val.get("model")?.as_str()?.trim();
    let (provider_name, model_id) = model_str.split_once('/')?;
    if provider_name.is_empty() || model_id.is_empty() {
        return None;
    }
    let options = val.get("provider")?.get(provider_name)?.get("options")?;
    let base_url = options.get("baseURL")?.as_str()?.trim().to_string();
    if base_url.is_empty() {
        return None;
    }
    let api_key = options
        .get("apiKey")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Some(ResolvedEndpoint {
        base_url,
        model: model_id.to_string(),
        api_key,
        source_label: format!("inherit:opencode ({provider_name}/{model_id})"),
    })
}

pub fn format_short_path(path: &Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rel) = path.strip_prefix(&home) {
            return format!("~/{}", rel.display());
        }
    }
    path.display().to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiLayoutState {
    #[serde(default = "default_true")]
    pub sidebar_visible: bool,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u16,
    #[serde(default = "default_split_ratio_pct")]
    pub split_ratio_pct: u8,
}

fn default_sidebar_width() -> u16 {
    28
}

fn default_split_ratio_pct() -> u8 {
    50
}

impl Default for UiLayoutState {
    fn default() -> Self {
        Self {
            sidebar_visible: true,
            sidebar_width: default_sidebar_width(),
            split_ratio_pct: default_split_ratio_pct(),
        }
    }
}

impl UiLayoutState {
    pub fn sanitized(self) -> Self {
        Self {
            sidebar_visible: self.sidebar_visible,
            sidebar_width: self.sidebar_width.clamp(20, 52),
            split_ratio_pct: self.split_ratio_pct.clamp(25, 75),
        }
    }

    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw)
            .map(Self::sanitized)
            .unwrap_or_default()
    }

    pub fn save_to_path(self, path: &Path) -> Result<(), String> {
        let clean = self.sanitized();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create layout state dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(&clean)
            .map_err(|e| format!("serialize layout state: {e}"))?;
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("layout.json"),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);
        fs::write(&tmp_path, json).map_err(|e| format!("write temp layout state: {e}"))?;
        if let Err(rename_err) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(path);
            if let Err(retry_err) = fs::rename(&tmp_path, path) {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("replace layout state: {rename_err}; retry: {retry_err}"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSessionEntry {
    pub name: String,
    #[serde(default)]
    pub title: String,
    pub harness: String,
    pub path: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceProfile {
    pub name: String,
    #[serde(default)]
    pub saved_at: u64,
    #[serde(default)]
    pub sessions: Vec<ProfileSessionEntry>,
    #[serde(default)]
    pub active_session: Option<String>,
    #[serde(default)]
    pub split_session: Option<String>,
    #[serde(default = "default_split_ratio_pct")]
    pub split_ratio_pct: u8,
    #[serde(default = "default_true")]
    pub sidebar_visible: bool,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u16,
}

impl WorkspaceProfile {
    pub fn sanitized(mut self) -> Self {
        self.name = self.name.trim().to_string();
        self.split_ratio_pct = self.split_ratio_pct.clamp(25, 75);
        self.sidebar_width = self.sidebar_width.clamp(20, 52);
        self.sessions
            .retain(|s| !s.path.trim().is_empty() && !s.name.trim().is_empty());
        self
    }
}

pub fn load_workspace_profiles_from(path: &Path) -> Vec<WorkspaceProfile> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(mut list) = serde_json::from_str::<Vec<WorkspaceProfile>>(&raw) else {
        return Vec::new();
    };
    list.retain(|p| !p.name.trim().is_empty());
    list.into_iter().map(WorkspaceProfile::sanitized).collect()
}

pub fn save_workspace_profiles_to(path: &Path, profiles: &[WorkspaceProfile]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create profiles state dir: {e}"))?;
    }
    let clean: Vec<WorkspaceProfile> = profiles
        .iter()
        .cloned()
        .map(WorkspaceProfile::sanitized)
        .filter(|p| !p.name.is_empty())
        .collect();
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|e| format!("serialize workspace profiles: {e}"))?;
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("profiles.json"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, json).map_err(|e| format!("write temp workspace profiles: {e}"))?;
    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(path);
        if let Err(retry_err) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!(
                "replace workspace profiles: {rename_err}; retry: {retry_err}"
            ));
        }
    }
    Ok(())
}

/// Insert or replace a workspace profile by trimmed name (case-insensitive) and move it to top (MRU).
/// Returns `Some(true)` if an existing profile was updated, `Some(false)` if inserted as new, `None` if name is empty.
pub fn upsert_workspace_profile(
    profiles: &mut Vec<WorkspaceProfile>,
    profile: WorkspaceProfile,
) -> Option<bool> {
    let clean = profile.sanitized();
    if clean.name.is_empty() {
        return None;
    }
    let key = clean.name.to_ascii_lowercase();
    let replaced = if let Some(pos) = profiles
        .iter()
        .position(|p| p.name.trim().to_ascii_lowercase() == key)
    {
        profiles.remove(pos);
        true
    } else {
        false
    };
    profiles.insert(0, clean);
    Some(replaced)
}

pub fn delete_workspace_profile(profiles: &mut Vec<WorkspaceProfile>, name: &str) -> bool {
    let key = name.trim().to_ascii_lowercase();
    if key.is_empty() {
        return false;
    }
    if let Some(pos) = profiles
        .iter()
        .position(|p| p.name.trim().to_ascii_lowercase() == key)
    {
        profiles.remove(pos);
        true
    } else {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileLookup<'a> {
    Found(&'a WorkspaceProfile),
    Ambiguous(Vec<&'a str>),
    NotFound,
}

/// Resolve a workspace profile by exact match, case-insensitive exact match, or unique prefix.
pub fn find_workspace_profile<'a>(
    profiles: &'a [WorkspaceProfile],
    query: &str,
) -> ProfileLookup<'a> {
    let q = query.trim();
    if q.is_empty() {
        return ProfileLookup::NotFound;
    }
    if let Some(p) = profiles.iter().find(|p| p.name == q) {
        return ProfileLookup::Found(p);
    }
    let ql = q.to_ascii_lowercase();
    if let Some(p) = profiles.iter().find(|p| p.name.to_ascii_lowercase() == ql) {
        return ProfileLookup::Found(p);
    }
    let matches: Vec<&WorkspaceProfile> = profiles
        .iter()
        .filter(|p| p.name.to_ascii_lowercase().starts_with(&ql))
        .collect();
    match matches.len() {
        0 => ProfileLookup::NotFound,
        1 => ProfileLookup::Found(matches[0]),
        _ => ProfileLookup::Ambiguous(matches.into_iter().map(|p| p.name.as_str()).collect()),
    }
}

pub fn filter_workspace_profiles<'a>(
    profiles: &'a [WorkspaceProfile],
    query: &str,
) -> Vec<(usize, &'a WorkspaceProfile)> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return profiles.iter().enumerate().collect();
    }
    profiles
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.name.to_ascii_lowercase().contains(&q)
                || p.sessions.iter().any(|s| {
                    s.name.to_ascii_lowercase().contains(&q)
                        || s.title.to_ascii_lowercase().contains(&q)
                        || s.harness.to_ascii_lowercase().contains(&q)
                        || s.path.to_ascii_lowercase().contains(&q)
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_id_normalization_and_cycling() {
        assert_eq!(normalize_theme_id("vivid"), "vivid");
        assert_eq!(normalize_theme_id("Tokyo-Night"), "tokyo");
        assert_eq!(normalize_theme_id("MOCHA"), "catppuccin");
        assert_eq!(normalize_theme_id("gruvbox-dark"), "gruvbox");
        assert_eq!(normalize_theme_id("light"), "solarized");
        assert_eq!(normalize_theme_id("neon"), "cyberpunk");
        assert_eq!(normalize_theme_id("hacker"), "matrix");
        assert_eq!(normalize_theme_id("cherry"), "sakura");
        assert_eq!(normalize_theme_id("frost"), "nord");
        assert_eq!(normalize_theme_id("zen"), "monochrome");
        assert_eq!(normalize_theme_id("unknown-theme"), "vivid");

        let mut cur = "vivid";
        let mut visited = vec![cur];
        for _ in 0..THEME_IDS.len() {
            cur = next_theme_id(cur);
            visited.push(cur);
        }
        assert_eq!(visited.first(), visited.last());
        assert_eq!(prev_theme_id("vivid"), THEME_IDS[THEME_IDS.len() - 1]);
        assert_eq!(prev_theme_id("tokyo"), "vivid");
    }

    #[test]
    fn hex_rgb_and_diy_themes_dir_and_banner_toml() {
        assert_eq!(parse_hex_rgb("#00f5d4"), Some((0, 245, 212)));
        assert_eq!(parse_hex_rgb("ff00aa"), Some((255, 0, 170)));
        assert_eq!(parse_hex_rgb("#0f8"), Some((0, 255, 136)));
        assert_eq!(parse_hex_rgb("invalid"), None);

        let dir = std::env::temp_dir().join(format!("qcin-diy-themes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("Ocean.toml"),
            "name = \"Ocean\"\nbase = \"nord\"\naccent_cyan = \"#00ffff\"\n",
        )
        .unwrap();
        fs::write(dir.join("broken.toml"), "base = [oops").unwrap();
        let loaded = load_custom_themes_from_dir(&dir);
        assert!(loaded.contains_key("ocean"));
        assert!(!loaded.contains_key("broken"));

        let next = cycle_theme_id("monochrome", &loaded, true);
        assert_eq!(next, "ocean");
        let prev = cycle_theme_id("ocean", &loaded, false);
        assert_eq!(prev, "monochrome");
        let wrap = cycle_theme_id("ocean", &loaded, true);
        assert_eq!(wrap, "vivid");

        let cfg: QcinConfig = toml::from_str(
            "banner_image = \"preset:crab\"\nbanner_height = 8\nwallpaper_image = \"preset:nebula\"\nwallpaper_style = \"rain\"\nwallpaper_opacity = 200\n[custom_themes.demo]\naccent_pink = \"#f0f\"\n",
        )
        .unwrap();
        assert_eq!(cfg.banner_image, "preset:crab");
        assert_eq!(cfg.banner_height, 8);
        assert!(cfg.custom_themes.contains_key("demo"));
        assert_eq!(next_banner_preset(""), "preset:qcin");
        assert_eq!(prev_banner_preset(""), "preset:cat");
        assert_eq!(cfg.wallpaper_image, "preset:nebula");
        assert_eq!(cfg.wallpaper_opacity.clamp(15, 100), 100);
        assert_eq!(next_wallpaper_preset(""), "preset:aurora");
        assert_eq!(prev_wallpaper_preset(""), "preset:topo");
        assert_eq!(next_wallpaper_preset("preset:wave"), "");
        assert_eq!(next_wallpaper_opacity(55), 75);
        assert_eq!(next_wallpaper_opacity(90), 35);

        // Verify try_load_from_path ignores legacy wallpaper_style and clamps opacity
        let wp_tmp = dir.join("wp-cfg.toml");
        fs::write(
            &wp_tmp,
            "wallpaper_image = \"preset:wave\"\nwallpaper_style = \"braille\"\nwallpaper_opacity = 3\n",
        )
        .unwrap();
        let loaded_cfg = QcinConfig::try_load_from_path(&wp_tmp).expect("load wp cfg");
        assert_eq!(loaded_cfg.wallpaper_image, "preset:wave");
        assert_eq!(loaded_cfg.wallpaper_opacity, 15);

        let def_cfg: QcinConfig = toml::from_str("").unwrap();
        assert_eq!(def_cfg.wallpaper_image, "");
        assert_eq!(def_cfg.wallpaper_opacity, 60);
        assert!(def_cfg.desktop_notifications);

        let no_notify: QcinConfig = toml::from_str("desktop_notifications = false\n").unwrap();
        assert!(!no_notify.desktop_notifications);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hot_reload_parses_valid_config_and_rejects_broken_toml() {
        let tmp = std::env::temp_dir().join(format!(
            "qcin-hotreload-test-{}.toml",
            std::process::id()
        ));
        let valid = r#"
workspace_dir = "~/MySpace"
default_harness = "codex"
theme = "Tokyo-Night"
"#;
        fs::write(&tmp, valid).unwrap();
        let s1 = file_stamp(&tmp).expect("stamp 1");
        let cfg = QcinConfig::try_load_from_path(&tmp).expect("valid config");
        assert_eq!(cfg.workspace_dir, "~/MySpace");
        assert_eq!(cfg.default_harness, "codex");
        assert_eq!(cfg.theme, "tokyo");
        assert!(!cfg.harnesses.is_empty());

        fs::write(&tmp, "theme = [unclosed_toml").unwrap();
        let s2 = file_stamp(&tmp).expect("stamp 2");
        assert_ne!(s1.len, s2.len);
        assert!(QcinConfig::try_load_from_path(&tmp).is_err());

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn parse_opencode_endpoint_reads_provider_and_model() {
        let json = r#"{
            "model": "magpie/iqoots/group/deepseek-v4.x",
            "provider": {
                "magpie": {
                    "options": {
                        "baseURL": "http://127.0.0.1:3425/v1",
                        "apiKey": "magpie"
                    }
                }
            }
        }"#;
        let ep = parse_opencode_endpoint(json).expect("opencode endpoint");
        assert_eq!(ep.base_url, "http://127.0.0.1:3425/v1");
        assert_eq!(ep.model, "iqoots/group/deepseek-v4.x");
        assert_eq!(ep.api_key, "magpie");
        assert_eq!(
            ep.source_label,
            "inherit:opencode (magpie/iqoots/group/deepseek-v4.x)"
        );
        assert!(parse_opencode_endpoint(r#"{"model":"no-slash"}"#).is_none());
    }

    #[test]
    fn custom_snippets_parse_and_prepend_before_builtins() {
        let raw = r#"
[[snippets]]
title = "安全审计"
body = "检查所有外部输入校验与路径穿越风险。"
"#;
        let cfg: QcinConfig = toml::from_str(raw).expect("parse snippets toml");
        let list = cfg.effective_snippets();
        assert_eq!(list[0].title, "安全审计");
        assert!(list.len() >= 7);
    }

    #[test]
    fn ui_layout_state_roundtrip_clamps_extremes_and_handles_corrupt_json() {
        let dir = std::env::temp_dir().join(format!("qcin_layout_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("layout.json");

        // Missing file -> defaults
        assert_eq!(UiLayoutState::load_from_path(&path), UiLayoutState::default());

        // Roundtrip custom layout
        let custom = UiLayoutState {
            sidebar_visible: false,
            sidebar_width: 36,
            split_ratio_pct: 62,
        };
        custom.save_to_path(&path).expect("save layout");
        assert_eq!(UiLayoutState::load_from_path(&path), custom);

        // Out-of-range values in JSON are safely clamped on load
        fs::write(
            &path,
            r#"{"sidebar_visible": true, "sidebar_width": 999, "split_ratio_pct": 5}"#,
        )
        .expect("write extreme json");
        let clamped = UiLayoutState::load_from_path(&path);
        assert_eq!(
            clamped,
            UiLayoutState {
                sidebar_visible: true,
                sidebar_width: 52,
                split_ratio_pct: 25,
            }
        );

        // Corrupt JSON -> graceful default fallback
        fs::write(&path, "{broken json").expect("write corrupt");
        assert_eq!(UiLayoutState::load_from_path(&path), UiLayoutState::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_snippet_crud_and_toml_roundtrip() {
        let mut cfg = QcinConfig::default();
        assert!(!cfg.add_custom_snippet("   ", "body"));
        assert!(!cfg.add_custom_snippet("title", "  \n "));
        assert!(cfg.add_custom_snippet("代码审查清单", "1. 检查并发安全\n2. 检查边界测试"));
        assert!(cfg.add_custom_snippet("发布前检查", "运行 cargo clippy 与 cargo test"));
        assert_eq!(cfg.snippets.len(), 2);
        // Newly added appears at index 0
        assert_eq!(cfg.snippets[0].title, "发布前检查");
        assert_eq!(cfg.snippets[0].body, "运行 cargo clippy 与 cargo test");

        // Upsert existing title updates body in place
        assert!(cfg.add_custom_snippet("代码审查清单", "更新后的多行清单\n第二行"));
        assert_eq!(cfg.snippets.len(), 2);
        assert_eq!(cfg.snippets[1].body, "更新后的多行清单\n第二行");

        // TOML round-trip preserves CJK & multiline custom snippets
        let raw = toml::to_string_pretty(&cfg).expect("serialize toml");
        let parsed: QcinConfig = toml::from_str(&raw).expect("parse toml");
        assert_eq!(parsed.snippets, cfg.snippets);
        assert_eq!(parsed.effective_snippets()[0].title, "发布前检查");

        // Built-in snippet cannot be removed
        let bi = &builtin_snippets()[0];
        assert!(!cfg.remove_custom_snippet(&bi.title, &bi.body));
        assert!(cfg.remove_custom_snippet("发布前检查", "运行 cargo clippy 与 cargo test"));
        assert_eq!(cfg.snippets.len(), 1);
    }

    #[test]
    fn workspace_profiles_crud_filter_and_atomic_roundtrip() {
        let dir = std::env::temp_dir().join(format!("qcin-profiles-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("profiles.json");

        let mut list = load_workspace_profiles_from(&path);
        assert!(list.is_empty());

        let p1 = WorkspaceProfile {
            name: "  Rust-Core  ".into(),
            saved_at: 100,
            sessions: vec![ProfileSessionEntry {
                name: "qcin".into(),
                title: "Qcin 主仓".into(),
                harness: "pi".into(),
                path: "/tmp/qcin".into(),
                pinned: true,
                external: true,
            }],
            active_session: Some("qcin".into()),
            split_session: None,
            split_ratio_pct: 99,
            sidebar_visible: true,
            sidebar_width: 12,
        };
        assert_eq!(upsert_workspace_profile(&mut list, p1), Some(false));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Rust-Core");
        assert_eq!(list[0].split_ratio_pct, 75);
        assert_eq!(list[0].sidebar_width, 20);

        let p2 = WorkspaceProfile {
            name: "Dual-Review".into(),
            saved_at: 200,
            sessions: vec![
                ProfileSessionEntry {
                    name: "backend".into(),
                    title: "后端".into(),
                    harness: "codex".into(),
                    path: "/tmp/api".into(),
                    pinned: false,
                    external: true,
                },
                ProfileSessionEntry {
                    name: "frontend".into(),
                    title: "前端".into(),
                    harness: "claude".into(),
                    path: "/tmp/web".into(),
                    pinned: true,
                    external: false,
                },
            ],
            active_session: Some("backend".into()),
            split_session: Some("frontend".into()),
            split_ratio_pct: 55,
            sidebar_visible: false,
            sidebar_width: 30,
        };
        assert_eq!(upsert_workspace_profile(&mut list, p2), Some(false));
        assert_eq!(list[0].name, "Dual-Review");

        // Case-insensitive overwrite bumps to index 0
        let p1_upd = WorkspaceProfile {
            name: "rust-core".into(),
            saved_at: 300,
            sessions: list[1].sessions.clone(),
            active_session: Some("qcin".into()),
            split_session: None,
            split_ratio_pct: 50,
            sidebar_visible: true,
            sidebar_width: 28,
        };
        assert_eq!(upsert_workspace_profile(&mut list, p1_upd), Some(true));
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "rust-core");
        assert_eq!(list[0].saved_at, 300);

        // Filter by harness / name / session title
        assert_eq!(filter_workspace_profiles(&list, "claude").len(), 1);
        assert_eq!(filter_workspace_profiles(&list, "qcin").len(), 1);
        assert_eq!(filter_workspace_profiles(&list, "").len(), 2);

        // Atomic save + reload
        save_workspace_profiles_to(&path, &list).expect("save profiles");
        let loaded = load_workspace_profiles_from(&path);
        assert_eq!(loaded, list);

        // Delete
        assert!(delete_workspace_profile(&mut list, "DUAL-REVIEW"));
        assert_eq!(list.len(), 1);
        assert!(!delete_workspace_profile(&mut list, "missing"));

        // Corrupt JSON -> graceful empty fallback
        fs::write(&path, "[not-json").expect("write corrupt");
        assert!(load_workspace_profiles_from(&path).is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_workspace_profile_supports_exact_ci_and_unique_prefix() {
        let mk = |name: &str| WorkspaceProfile {
            name: name.into(),
            saved_at: 1,
            sessions: Vec::new(),
            active_session: None,
            split_session: None,
            split_ratio_pct: 50,
            sidebar_visible: true,
            sidebar_width: 28,
        };
        let list = vec![mk("Rust-Core"), mk("Rust-GUI"), mk("Web-Stack")];
        assert!(matches!(
            find_workspace_profile(&list, "Rust-Core"),
            ProfileLookup::Found(p) if p.name == "Rust-Core"
        ));
        assert!(matches!(
            find_workspace_profile(&list, "web-stack"),
            ProfileLookup::Found(p) if p.name == "Web-Stack"
        ));
        assert!(matches!(
            find_workspace_profile(&list, "web"),
            ProfileLookup::Found(p) if p.name == "Web-Stack"
        ));
        assert!(matches!(
            find_workspace_profile(&list, "rust"),
            ProfileLookup::Ambiguous(v) if v == vec!["Rust-Core", "Rust-GUI"]
        ));
        assert_eq!(find_workspace_profile(&list, "nope"), ProfileLookup::NotFound);
        assert_eq!(find_workspace_profile(&list, "   "), ProfileLookup::NotFound);
    }
}
