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

pub const THEME_IDS: [&str; 5] = ["vivid", "tokyo", "catppuccin", "gruvbox", "solarized"];

pub fn normalize_theme_id(name: &str) -> &'static str {
    match name.trim().to_ascii_lowercase().as_str() {
        "tokyo" | "tokyo-night" | "tokyonight" => "tokyo",
        "catppuccin" | "mocha" | "catppuccin-mocha" => "catppuccin",
        "gruvbox" | "gruvbox-dark" => "gruvbox",
        "solarized" | "solarized-light" | "light" => "solarized",
        _ => "vivid",
    }
}

pub fn next_theme_id(current: &str) -> &'static str {
    let cur = normalize_theme_id(current);
    let pos = THEME_IDS.iter().position(|&t| t == cur).unwrap_or(0);
    THEME_IDS[(pos + 1) % THEME_IDS.len()]
}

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
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".config")
        });
        base.join("qcin").join("config.toml")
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

    pub fn try_load_from_path(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("read config: {e}"))?;
        let mut cfg = toml::from_str::<QcinConfig>(&text).map_err(|e| format!("parse toml: {e}"))?;
        cfg.theme = normalize_theme_id(&cfg.theme).to_string();
        if cfg.harnesses.is_empty() {
            cfg.harnesses = default_harnesses();
        }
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
        assert_eq!(normalize_theme_id("unknown-theme"), "vivid");

        let mut cur = "vivid";
        let mut visited = vec![cur];
        for _ in 0..THEME_IDS.len() {
            cur = next_theme_id(cur);
            visited.push(cur);
        }
        assert_eq!(visited.first(), visited.last());
        assert_eq!(prev_theme_id("vivid"), "solarized");
        assert_eq!(prev_theme_id("tokyo"), "vivid");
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
}
