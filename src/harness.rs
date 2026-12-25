use crate::config::HarnessConfig;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_SCAN_DEPTH: usize = 3;
const MAX_FILES_PER_DIR: usize = 64;
const MAX_FILE_BYTES: u64 = 128 * 1024;
const MAX_WRAPPER_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarnessKind {
    Pi,
    Codex,
    Claude,
    OpenCode,
    Generic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlashSource {
    Builtin,
    Skill,
    Prompt,
    Extension,
    Custom,
}

impl SlashSource {
    pub fn badge(self) -> Option<&'static str> {
        match self {
            Self::Builtin => None,
            Self::Skill => Some("skill"),
            Self::Prompt => Some("prompt"),
            Self::Extension => Some("ext"),
            Self::Custom => Some("cmd"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashCommand {
    pub name: String,
    pub arg_hint: Option<String>,
    pub description: String,
    pub source: SlashSource,
    pub takes_required_arg: bool,
}

impl SlashCommand {
    fn builtin(
        name: &str,
        arg_hint: Option<&str>,
        description: &str,
        takes_required_arg: bool,
    ) -> Self {
        Self {
            name: name.to_string(),
            arg_hint: arg_hint.map(std::string::ToString::to_string),
            description: description.to_string(),
            source: SlashSource::Builtin,
            takes_required_arg,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessProfile {
    pub kind: HarnessKind,
    pub harness_name: String,
    pub active_model: Option<String>,
    pub detail: Option<String>,
    pub commands: Vec<SlashCommand>,
}

impl HarnessProfile {
    pub fn display_summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(ref model) = self.active_model {
            let short = shorten_model_label(model);
            if !short.is_empty() {
                parts.push(short);
            }
        }
        if let Some(ref detail) = self.detail {
            let d = detail.trim();
            if !d.is_empty() {
                parts.push(d.to_string());
            }
        }
        parts.join(" · ")
    }
}

/// Detect the harness family from `name` and `cfg.cmd` FIRST, falling back to `cfg.config_source`.
/// This ensures an OpenCode config with legacy `config_source = "pi"` still resolves as `OpenCode`.
pub fn detect_harness_kind(name: &str, cfg: Option<&HarnessConfig>) -> HarnessKind {
    let name_l = name.trim().to_ascii_lowercase();
    let cmd_l = cfg
        .map(|c| c.cmd.trim().to_ascii_lowercase())
        .unwrap_or_default();

    for candidate in [name_l.as_str(), cmd_l.as_str()] {
        if candidate.is_empty() {
            continue;
        }
        if candidate.contains("opencode") {
            return HarnessKind::OpenCode;
        }
        if candidate.contains("codex") {
            return HarnessKind::Codex;
        }
        if candidate.contains("claude") {
            return HarnessKind::Claude;
        }
        if is_pi_identifier(candidate) {
            return HarnessKind::Pi;
        }
    }

    if let Some(src) = cfg
        .and_then(|c| c.config_source.as_deref())
        .map(|s| s.trim().to_ascii_lowercase())
    {
        match src.as_str() {
            "opencode" => return HarnessKind::OpenCode,
            "codex" => return HarnessKind::Codex,
            "claude" => return HarnessKind::Claude,
            "pi" => return HarnessKind::Pi,
            _ => {}
        }
    }

    HarnessKind::Generic
}

fn is_pi_identifier(lower: &str) -> bool {
    let base = lower
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(lower)
        .trim();
    let stem = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".cmd"))
        .or_else(|| base.strip_suffix(".bat"))
        .unwrap_or(base);
    stem == "pi" || stem.starts_with("pi-")
}

/// Shorten multi-segment model IDs (e.g. `iqoots/group/deepseek-v4.x` -> `deepseek-v4.x`)
/// while preserving suffixes such as `[1m]`.
pub fn shorten_model_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let segs: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() >= 2 {
        segs[segs.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn inspect_harness_profile(
    harness_name: &str,
    cfg: Option<&HarnessConfig>,
    workspace_dir: &Path,
) -> HarnessProfile {
    let kind = detect_harness_kind(harness_name, cfg);
    let home = dirs::home_dir();

    let mut profile = match kind {
        HarnessKind::Pi => inspect_pi_profile(harness_name, cfg, home.as_deref(), workspace_dir),
        HarnessKind::Codex => inspect_codex_profile(harness_name, home.as_deref(), workspace_dir),
        HarnessKind::Claude => inspect_claude_profile(harness_name, home.as_deref(), workspace_dir),
        HarnessKind::OpenCode => {
            inspect_opencode_profile(harness_name, home.as_deref(), workspace_dir)
        }
        HarnessKind::Generic => HarnessProfile {
            kind: HarnessKind::Generic,
            harness_name: harness_name.to_string(),
            active_model: None,
            detail: cfg.map(|c| c.cmd.clone()),
            commands: generic_builtin_commands(),
        },
    };

    dedup_commands(&mut profile.commands);
    profile
}

fn dedup_commands(cmds: &mut Vec<SlashCommand>) {
    let mut seen = HashSet::new();
    cmds.retain(|cmd| {
        let key = cmd.name.trim().to_ascii_lowercase();
        if key.is_empty() {
            return false;
        }
        seen.insert(key)
    });
}

fn inspect_pi_profile(
    harness_name: &str,
    cfg: Option<&HarnessConfig>,
    home: Option<&Path>,
    workspace_dir: &Path,
) -> HarnessProfile {
    let pi_agent_dir = std::env::var("PI_CODING_AGENT_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".pi").join("agent")));

    let mut active_model = None;
    let mut detail = None;
    let mut settings_json: Option<serde_json::Value> = None;

    if let Some(ref agent_dir) = pi_agent_dir {
        if let Some(text) = read_bounded_text(&agent_dir.join("settings.json"), MAX_FILE_BYTES) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                active_model = val
                    .get("defaultModel")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                detail = val
                    .get("defaultThinkingLevel")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                settings_json = Some(val);
            }
        }
    }

    let mut commands = pi_builtin_commands();

    // Skills
    if let Some(ref agent_dir) = pi_agent_dir {
        discover_skill_commands(&agent_dir.join("skills"), "skill:", &mut commands);
    }
    discover_skill_commands(&workspace_dir.join(".pi").join("skills"), "skill:", &mut commands);

    // Prompts
    if let Some(ref agent_dir) = pi_agent_dir {
        discover_flat_markdown_commands(
            &agent_dir.join("prompts"),
            "",
            SlashSource::Prompt,
            &mut commands,
        );
    }
    discover_flat_markdown_commands(
        &workspace_dir.join(".pi").join("prompts"),
        "",
        SlashSource::Prompt,
        &mut commands,
    );

    // Extensions (respect wrapper scripts using --no-extensions, e.g. pi-pure)
    if let Some(ref agent_dir) = pi_agent_dir {
        let wrapper_targets = cfg
            .and_then(|c| resolve_executable_path(&c.cmd))
            .and_then(|p| parse_pi_wrapper_extensions(&p, home));

        if let Some(targets) = wrapper_targets {
            for target in targets {
                scan_extension_target(&target, &mut commands);
            }
        } else {
            scan_extension_target(&agent_dir.join("extensions"), &mut commands);
            if let Some(packages) = settings_json
                .as_ref()
                .and_then(|v| v.get("packages"))
                .and_then(|v| v.as_array())
            {
                let nm = agent_dir.join("npm").join("node_modules");
                for pkg_val in packages {
                    let Some(spec) = pkg_val.as_str() else {
                        continue;
                    };
                    if let Some(pkg_name) = spec.strip_prefix("npm:") {
                        let pkg_root = nm.join(pkg_name);
                        if pkg_root.is_dir() {
                            scan_extension_target(&pkg_root.join("extensions"), &mut commands);
                            scan_extension_target(
                                &pkg_root.join("src").join("slash"),
                                &mut commands,
                            );
                        }
                    }
                }
            }
        }
    }

    HarnessProfile {
        kind: HarnessKind::Pi,
        harness_name: harness_name.to_string(),
        active_model,
        detail,
        commands,
    }
}

fn inspect_codex_profile(
    harness_name: &str,
    home: Option<&Path>,
    workspace_dir: &Path,
) -> HarnessProfile {
    let mut active_model = None;
    let mut detail = None;

    if let Some(h) = home {
        if let Some(raw) = read_bounded_text(&h.join(".codex").join("config.toml"), MAX_FILE_BYTES) {
            if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
                active_model = val
                    .get("model")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                detail = val
                    .get("model_reasoning_effort")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
        }
    }

    let mut commands = codex_builtin_commands();
    if let Some(h) = home {
        discover_flat_markdown_commands(
            &h.join(".codex").join("prompts"),
            "prompts:",
            SlashSource::Prompt,
            &mut commands,
        );
    }
    discover_flat_markdown_commands(
        &workspace_dir.join(".codex").join("prompts"),
        "prompts:",
        SlashSource::Prompt,
        &mut commands,
    );

    HarnessProfile {
        kind: HarnessKind::Codex,
        harness_name: harness_name.to_string(),
        active_model,
        detail,
        commands,
    }
}

fn inspect_claude_profile(
    harness_name: &str,
    home: Option<&Path>,
    workspace_dir: &Path,
) -> HarnessProfile {
    let mut active_model = None;
    let mut detail = None;

    if let Some(h) = home {
        if let Some(raw) =
            read_bounded_text(&h.join(".claude").join("settings.json"), MAX_FILE_BYTES)
        {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let env_tbl = val.get("env");
                active_model = val
                    .get("model")
                    .and_then(|v| v.as_str())
                    .or_else(|| {
                        env_tbl
                            .and_then(|e| e.get("ANTHROPIC_MODEL"))
                            .and_then(|v| v.as_str())
                    })
                    .or_else(|| {
                        env_tbl
                            .and_then(|e| e.get("ANTHROPIC_DEFAULT_SONNET_MODEL"))
                            .and_then(|v| v.as_str())
                    })
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                detail = env_tbl
                    .and_then(|e| e.get("CLAUDE_CODE_EFFORT_LEVEL"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
        }
    }

    let mut commands = claude_builtin_commands();
    if let Some(h) = home {
        discover_nested_markdown_commands(
            &h.join(".claude").join("commands"),
            SlashSource::Custom,
            &mut commands,
        );
        discover_skill_commands(&h.join(".claude").join("skills"), "", &mut commands);
    }
    discover_nested_markdown_commands(
        &workspace_dir.join(".claude").join("commands"),
        SlashSource::Custom,
        &mut commands,
    );
    discover_skill_commands(&workspace_dir.join(".claude").join("skills"), "", &mut commands);

    HarnessProfile {
        kind: HarnessKind::Claude,
        harness_name: harness_name.to_string(),
        active_model,
        detail,
        commands,
    }
}

fn inspect_opencode_profile(
    harness_name: &str,
    home: Option<&Path>,
    workspace_dir: &Path,
) -> HarnessProfile {
    let mut active_model = None;
    let mut detail = None;
    let mut commands = opencode_builtin_commands();

    let cfg_path = home
        .map(|h| h.join(".config").join("opencode").join("opencode.json"))
        .filter(|p| p.is_file())
        .or_else(|| {
            dirs::config_dir()
                .map(|c| c.join("opencode").join("opencode.json"))
                .filter(|p| p.is_file())
        });

    if let Some(path) = cfg_path {
        if let Some(raw) = read_bounded_text(&path, MAX_FILE_BYTES) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(model_str) = val
                    .get("model")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if let Some((provider, rest)) = model_str.split_once('/') {
                        if !provider.is_empty() && provider.len() <= 24 && !rest.is_empty() {
                            detail = Some(provider.to_string());
                        }
                    }
                    active_model = Some(model_str.to_string());
                }
                if let Some(cmd_obj) = val.get("command").and_then(|v| v.as_object()) {
                    for (name, spec) in cmd_obj {
                        let desc = spec
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or("自定义命令")
                            .trim()
                            .to_string();
                        commands.push(SlashCommand {
                            name: name.clone(),
                            arg_hint: None,
                            description: desc,
                            source: SlashSource::Custom,
                            takes_required_arg: false,
                        });
                    }
                }
            }
        }
    }

    let opencode_cfg_dirs = {
        let mut v = Vec::new();
        if let Some(h) = home {
            v.push(h.join(".config").join("opencode"));
        }
        if let Some(c) = dirs::config_dir() {
            let p = c.join("opencode");
            if !v.contains(&p) {
                v.push(p);
            }
        }
        v.push(workspace_dir.join(".opencode"));
        v
    };

    for dir in opencode_cfg_dirs {
        discover_flat_markdown_commands(&dir.join("command"), "", SlashSource::Custom, &mut commands);
        discover_flat_markdown_commands(
            &dir.join("commands"),
            "",
            SlashSource::Custom,
            &mut commands,
        );
        discover_skill_commands(&dir.join("skills"), "", &mut commands);
    }

    HarnessProfile {
        kind: HarnessKind::OpenCode,
        harness_name: harness_name.to_string(),
        active_model,
        detail,
        commands,
    }
}

fn pi_builtin_commands() -> Vec<SlashCommand> {
    vec![
        SlashCommand::builtin("model", Some("<provider/model>"), "切换模型", false),
        SlashCommand::builtin("thinking", Some("<level>"), "调整推理深度", false),
        SlashCommand::builtin("settings", None, "打开设置菜单", false),
        SlashCommand::builtin("compact", Some("[instructions]"), "压缩会话上下文", false),
        SlashCommand::builtin("resume", None, "恢复其他会话", false),
        SlashCommand::builtin("tree", None, "浏览会话分支树", false),
        SlashCommand::builtin("scoped-models", None, "配置快捷切换模型", false),
        SlashCommand::builtin("session", None, "查看会话统计信息", false),
        SlashCommand::builtin("name", Some("<name>"), "设置会话显示名称", true),
        SlashCommand::builtin("export", Some("[path]"), "导出会话为 HTML/JSONL", false),
        SlashCommand::builtin("import", Some("<path>"), "导入 JSONL 会话", true),
        SlashCommand::builtin("fork", None, "从历史消息分叉会话", false),
        SlashCommand::builtin("clone", None, "克隆当前会话", false),
        SlashCommand::builtin("share", None, "分享会话", false),
        SlashCommand::builtin("copy", None, "复制最后一条回复", false),
        SlashCommand::builtin("login", Some("[provider]"), "配置 Provider 认证", false),
        SlashCommand::builtin("logout", None, "移除 Provider 认证", false),
        SlashCommand::builtin("hotkeys", None, "查看快捷键列表", false),
        SlashCommand::builtin("reload", None, "重载扩展与配置", false),
        SlashCommand::builtin("trust", None, "信任当前项目目录", false),
        SlashCommand::builtin("new", None, "开启新会话", false),
        SlashCommand::builtin("changelog", None, "查看更新日志", false),
        SlashCommand::builtin("bug", Some("<desc>"), "反馈问题", true),
        SlashCommand::builtin("quit", None, "退出 Pi", false),
    ]
}

fn codex_builtin_commands() -> Vec<SlashCommand> {
    vec![
        SlashCommand::builtin("model", Some("[model]"), "切换模型与推理强度", false),
        SlashCommand::builtin("review", Some("[instructions]"), "代码审查当前改动", false),
        SlashCommand::builtin("init", None, "初始化 AGENTS.md", false),
        SlashCommand::builtin("compact", None, "压缩会话上下文", false),
        SlashCommand::builtin("status", None, "查看会话状态与用量", false),
        SlashCommand::builtin("approvals", None, "切换审批策略", false),
        SlashCommand::builtin("permissions", None, "查看或调整沙箱权限", false),
        SlashCommand::builtin("diff", None, "查看当前 Git Diff", false),
        SlashCommand::builtin("mcp", None, "查看 MCP 工具连接", false),
        SlashCommand::builtin("plan", None, "切换计划模式", false),
        SlashCommand::builtin("skills", None, "列出可用 Skills", false),
        SlashCommand::builtin("mention", Some("<path>"), "引用文件到对话", true),
        SlashCommand::builtin("new", None, "开启新会话", false),
        SlashCommand::builtin("resume", None, "恢复历史会话", false),
        SlashCommand::builtin("fork", None, "分叉当前会话", false),
        SlashCommand::builtin("personality", None, "切换沟通风格", false),
        SlashCommand::builtin("logout", None, "退出登录", false),
        SlashCommand::builtin("quit", None, "退出 Codex", false),
    ]
}

fn claude_builtin_commands() -> Vec<SlashCommand> {
    vec![
        SlashCommand::builtin("model", Some("[model]"), "切换模型", false),
        SlashCommand::builtin("init", None, "生成 CLAUDE.md", false),
        SlashCommand::builtin("review", None, "审查本地代码改动", false),
        SlashCommand::builtin("compact", Some("[focus]"), "压缩会话上下文", false),
        SlashCommand::builtin("clear", None, "清空对话开始新任务", false),
        SlashCommand::builtin("mcp", None, "管理 MCP 服务连接", false),
        SlashCommand::builtin("memory", None, "编辑 CLAUDE.md 记忆", false),
        SlashCommand::builtin("config", None, "打开配置面板", false),
        SlashCommand::builtin("permissions", None, "管理权限规则", false),
        SlashCommand::builtin("plan", None, "进入计划模式", false),
        SlashCommand::builtin("status", None, "查看会话与账户状态", false),
        SlashCommand::builtin("cost", None, "查看 Token 与费用", false),
        SlashCommand::builtin("context", None, "查看上下文占用明细", false),
        SlashCommand::builtin("agents", None, "管理子 Agent", false),
        SlashCommand::builtin("hooks", None, "查看 Hooks 配置", false),
        SlashCommand::builtin("plugin", None, "管理插件", false),
        SlashCommand::builtin("resume", None, "恢复历史会话", false),
        SlashCommand::builtin("rewind", None, "回滚对话或文件状态", false),
        SlashCommand::builtin("doctor", None, "诊断安装环境", false),
        SlashCommand::builtin("vim", None, "切换 Vim 编辑模式", false),
        SlashCommand::builtin("login", None, "登录账户", false),
        SlashCommand::builtin("help", None, "查看帮助", false),
        SlashCommand::builtin("exit", None, "退出 Claude Code", false),
    ]
}

fn opencode_builtin_commands() -> Vec<SlashCommand> {
    vec![
        SlashCommand::builtin("models", None, "切换模型", false),
        SlashCommand::builtin("sessions", None, "浏览与切换会话", false),
        SlashCommand::builtin("init", None, "生成 AGENTS.md", false),
        SlashCommand::builtin("compact", None, "压缩会话上下文", false),
        SlashCommand::builtin("new", None, "开启新会话", false),
        SlashCommand::builtin("themes", None, "切换界面主题", false),
        SlashCommand::builtin("agents", None, "切换 Agent 模式", false),
        SlashCommand::builtin("connect", None, "连接 Provider", false),
        SlashCommand::builtin("export", None, "导出当前会话", false),
        SlashCommand::builtin("share", None, "分享会话链接", false),
        SlashCommand::builtin("undo", None, "撤销上一轮改动", false),
        SlashCommand::builtin("redo", None, "重做改动", false),
        SlashCommand::builtin("status", None, "查看服务与模型状态", false),
        SlashCommand::builtin("details", None, "切换工具输出详情", false),
        SlashCommand::builtin("thinking", None, "切换思考过程显示", false),
        SlashCommand::builtin("editor", None, "打开外部编辑器", false),
        SlashCommand::builtin("help", None, "查看帮助", false),
        SlashCommand::builtin("exit", None, "退出 OpenCode", false),
    ]
}

fn generic_builtin_commands() -> Vec<SlashCommand> {
    vec![
        SlashCommand::builtin("help", None, "查看帮助", false),
        SlashCommand::builtin("model", None, "切换模型", false),
        SlashCommand::builtin("compact", None, "压缩会话上下文", false),
        SlashCommand::builtin("clear", None, "清空当前对话", false),
        SlashCommand::builtin("exit", None, "退出", false),
    ]
}

fn read_bounded_text(path: &Path, max_bytes: u64) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max_bytes {
        return None;
    }
    fs::read_to_string(path).ok()
}

/// Extract a scalar field from leading YAML frontmatter (`--- ... ---`).
pub fn parse_frontmatter_field(content: &str, key: &str) -> Option<String> {
    let trimmed = content.trim_start_matches('\u{feff}');
    let rest = trimmed
        .strip_prefix("---\r\n")
        .or_else(|| trimmed.strip_prefix("---\n"))?;
    let end = rest
        .find("\n---\r\n")
        .or_else(|| rest.find("\n---\n"))
        .or_else(|| {
            if rest.ends_with("\n---") {
                Some(rest.len() - 4)
            } else {
                None
            }
        })?;
    let header = &rest[..end];
    let target = key.trim();
    for line in header.lines() {
        let l = line.trim();
        let Some((k, v)) = l.split_once(':') else {
            continue;
        };
        if k.trim().eq_ignore_ascii_case(target) {
            let val = v.trim().trim_matches('"').trim_matches('\'').trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

/// Parse `registerCommand("name", { description: "..." })` declarations from TS/JS source.
pub fn extract_register_commands_from_source(content: &str) -> Vec<(String, String)> {
    const NEEDLE: &str = "registerCommand(";
    let mut results = Vec::new();
    let mut offset = 0usize;

    while let Some(rel) = content[offset..].find(NEEDLE) {
        let start = offset + rel + NEEDLE.len();
        offset = start;
        let rest = &content[start..];
        let after_ws = rest.trim_start();
        let Some(quote) = after_ws.chars().next().filter(|&c| c == '"' || c == '\'') else {
            continue;
        };
        let inner = &after_ws[quote.len_utf8()..];
        let Some(name_end) = inner.find(quote) else {
            continue;
        };
        let name = inner[..name_end].trim();
        if name.is_empty()
            || name.len() > 48
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':')
        {
            continue;
        }

        // Look ahead up to ~320 bytes for `description: "..."` / `'...'` / `` `...` ``
        let window_end = inner[name_end..]
            .char_indices()
            .take_while(|(i, _)| *i <= 320)
            .last()
            .map(|(i, c)| name_end + i + c.len_utf8())
            .unwrap_or(name_end);
        let snippet = &inner[name_end..window_end];
        let description = extract_js_description(snippet).unwrap_or_default();
        results.push((name.to_string(), description));
    }

    results
}

fn extract_js_description(snippet: &str) -> Option<String> {
    let key_idx = snippet.find("description")?;
    let after_key = snippet[key_idx + "description".len()..].trim_start();
    let after_colon = after_key.strip_prefix(':')?.trim_start();
    let quote = after_colon
        .chars()
        .next()
        .filter(|&c| c == '"' || c == '\'' || c == '`')?;
    let body = &after_colon[quote.len_utf8()..];
    let end = body.find(quote)?;
    let desc = body[..end].trim();
    if desc.is_empty() {
        None
    } else {
        Some(desc.to_string())
    }
}

fn discover_skill_commands(dir: &Path, prefix: &str, out: &mut Vec<SlashCommand>) {
    if !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        if count >= MAX_FILES_PER_DIR {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            let skill_md = path.join("SKILL.md");
            if let Some(content) = read_bounded_text(&skill_md, MAX_FILE_BYTES) {
                let fallback = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .trim();
                let name = parse_frontmatter_field(&content, "name")
                    .unwrap_or_else(|| fallback.to_string());
                if !name.is_empty() {
                    let desc = parse_frontmatter_field(&content, "description")
                        .unwrap_or_else(|| "Skill".to_string());
                    out.push(SlashCommand {
                        name: format!("{prefix}{name}"),
                        arg_hint: None,
                        description: desc,
                        source: SlashSource::Skill,
                        takes_required_arg: false,
                    });
                    count += 1;
                }
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            if let Some(content) = read_bounded_text(&path, MAX_FILE_BYTES) {
                let fallback = path
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .trim();
                let name = parse_frontmatter_field(&content, "name")
                    .unwrap_or_else(|| fallback.to_string());
                if !name.is_empty() {
                    let desc = parse_frontmatter_field(&content, "description")
                        .unwrap_or_else(|| "Skill".to_string());
                    out.push(SlashCommand {
                        name: format!("{prefix}{name}"),
                        arg_hint: None,
                        description: desc,
                        source: SlashSource::Skill,
                        takes_required_arg: false,
                    });
                    count += 1;
                }
            }
        }
    }
}

fn discover_flat_markdown_commands(
    dir: &Path,
    prefix: &str,
    source: SlashSource,
    out: &mut Vec<SlashCommand>,
) {
    if !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut count = 0usize;
    for entry in entries.flatten() {
        if count >= MAX_FILES_PER_DIR {
            break;
        }
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let content = read_bounded_text(&path, MAX_FILE_BYTES).unwrap_or_default();
        let desc = parse_frontmatter_field(&content, "description")
            .unwrap_or_else(|| "自定义模板".to_string());
        out.push(SlashCommand {
            name: format!("{prefix}{stem}"),
            arg_hint: None,
            description: desc,
            source,
            takes_required_arg: false,
        });
        count += 1;
    }
}

fn discover_nested_markdown_commands(dir: &Path, source: SlashSource, out: &mut Vec<SlashCommand>) {
    let mut files = Vec::new();
    collect_files_bounded(dir, dir, MAX_SCAN_DEPTH, &["md"], &mut files);
    for path in files {
        let Ok(rel) = path.strip_prefix(dir) else {
            continue;
        };
        let mut parts: Vec<String> = Vec::new();
        for comp in rel.components() {
            if let Some(s) = comp.as_os_str().to_str() {
                parts.push(s.to_string());
            }
        }
        if let Some(last) = parts.last_mut() {
            if let Some(stripped) = last.strip_suffix(".md") {
                *last = stripped.to_string();
            }
        }
        let name = parts.join(":");
        if name.is_empty() {
            continue;
        }
        let content = read_bounded_text(&path, MAX_FILE_BYTES).unwrap_or_default();
        let desc = parse_frontmatter_field(&content, "description")
            .unwrap_or_else(|| "自定义命令".to_string());
        out.push(SlashCommand {
            name,
            arg_hint: None,
            description: desc,
            source,
            takes_required_arg: false,
        });
    }
}

fn collect_files_bounded(
    _root: &Path,
    dir: &Path,
    depth: usize,
    exts: &[&str],
    out: &mut Vec<PathBuf>,
) {
    if depth == 0 || !dir.is_dir() || out.len() >= MAX_FILES_PER_DIR {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_FILES_PER_DIR {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if fname == "node_modules" || fname.starts_with('.') {
                continue;
            }
            collect_files_bounded(_root, &path, depth - 1, exts, out);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if exts.iter().any(|allowed| allowed.eq_ignore_ascii_case(ext)) {
                out.push(path);
            }
        }
    }
}

fn resolve_executable_path(cmd: &str) -> Option<PathBuf> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = PathBuf::from(trimmed);
    if trimmed.contains('/') || trimmed.contains('\\') {
        return direct.is_file().then_some(direct);
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(trimmed);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// If a Pi wrapper script (e.g. `pi-pure`) passes `--no-extensions`, return only its `-e <path>` targets.
fn parse_pi_wrapper_extensions(path: &Path, home: Option<&Path>) -> Option<Vec<PathBuf>> {
    let script = read_bounded_text(path, MAX_WRAPPER_BYTES)?;
    if !script.starts_with("#!") || !script.contains("--no-extensions") {
        return None;
    }
    let home_str = home.map(|h| h.to_string_lossy().to_string()).unwrap_or_default();
    let mut targets = Vec::new();
    let tokens: Vec<&str> = script.split_whitespace().collect();
    let mut i = 0usize;
    while i < tokens.len() {
        if (tokens[i] == "-e" || tokens[i] == "--extension") && i + 1 < tokens.len() {
            let raw = tokens[i + 1]
                .trim_matches('"')
                .trim_matches('\'')
                .trim_end_matches('\\');
            let expanded = if !home_str.is_empty() {
                raw.replace("$HOME", &home_str)
                    .replace("${HOME}", &home_str)
            } else {
                raw.to_string()
            };
            let p = crate::config::expand_tilde(&expanded);
            if p.exists() {
                targets.push(p);
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    Some(targets)
}

fn scan_extension_target(target: &Path, out: &mut Vec<SlashCommand>) {
    let mut files = Vec::new();
    if target.is_file() {
        files.push(target.to_path_buf());
    } else if target.is_dir() {
        let ext_sub = target.join("extensions");
        let scan_dir = if ext_sub.is_dir() {
            ext_sub
        } else {
            target.to_path_buf()
        };
        collect_files_bounded(&scan_dir, &scan_dir, MAX_SCAN_DEPTH, &["ts", "js"], &mut files);
    }

    for file in files {
        let Some(src) = read_bounded_text(&file, MAX_FILE_BYTES) else {
            continue;
        };
        for (name, desc) in extract_register_commands_from_source(&src) {
            let desc_l = desc.to_ascii_lowercase();
            if desc_l.contains("bridge") || desc_l.contains("internal") {
                continue;
            }
            out.push(SlashCommand {
                name,
                arg_hint: None,
                description: if desc.is_empty() {
                    "扩展命令".to_string()
                } else {
                    desc
                },
                source: SlashSource::Extension,
                takes_required_arg: false,
            });
        }
    }
}

/// Returns the active slash query (without the leading `/`) when the draft input is in
/// single-token slash completion mode (e.g. `/` -> `""`, `/mo` -> `"mo"`, `/model ` -> `None`).
pub fn active_slash_query(text: &str, cursor_char_idx: usize, dismissed: bool) -> Option<&str> {
    if dismissed || cursor_char_idx < 1 || !text.starts_with('/') {
        return None;
    }
    if text.contains('\n') || text.chars().any(char::is_whitespace) {
        return None;
    }
    Some(&text[1..])
}

/// Filter and rank slash commands against `query`.
/// Ranking: exact name (120) > name prefix (100) > name substring (80)
///          > name fuzzy subsequence (60) > description substring (40, CJK-safe).
pub fn filter_slash_commands<'a>(
    commands: &'a [SlashCommand],
    query: &str,
) -> Vec<&'a SlashCommand> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return commands.iter().collect();
    }

    let mut scored: Vec<(u8, usize, &'a SlashCommand)> = commands
        .iter()
        .enumerate()
        .filter_map(|(idx, cmd)| {
            let name_l = cmd.name.to_lowercase();
            let desc_l = cmd.description.to_lowercase();
            let score = if name_l == q {
                120
            } else if name_l.starts_with(&q) {
                100
            } else if name_l.contains(&q) {
                80
            } else if is_subsequence(&name_l, &q) {
                60
            } else if desc_l.contains(&q) {
                40
            } else {
                return None;
            };
            Some((score, idx, cmd))
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, c)| c).collect()
}

fn is_subsequence(haystack: &str, needle: &str) -> bool {
    let mut chars = needle.chars().peekable();
    for ch in haystack.chars() {
        if let Some(&nc) = chars.peek() {
            if ch == nc {
                chars.next();
            }
        } else {
            return true;
        }
    }
    chars.peek().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PromptMode;

    fn cfg_with(cmd: &str, config_source: Option<&str>) -> HarnessConfig {
        HarnessConfig {
            cmd: cmd.to_string(),
            extra_args: vec![],
            resume_args: vec![],
            prompt_mode: PromptMode::Arg,
            config_source: config_source.map(std::string::ToString::to_string),
        }
    }

    #[test]
    fn detect_harness_kind_prioritizes_name_and_cmd_over_legacy_config_source() {
        // Legacy user config.toml often had opencode.config_source = "pi"
        let oc = cfg_with("opencode", Some("pi"));
        assert_eq!(detect_harness_kind("opencode", Some(&oc)), HarnessKind::OpenCode);

        let pi_pure = cfg_with("pi-pure", Some("pi"));
        assert_eq!(detect_harness_kind("pi", Some(&pi_pure)), HarnessKind::Pi);
        assert_eq!(detect_harness_kind("custom", Some(&pi_pure)), HarnessKind::Pi);

        let cdx = cfg_with("codex", Some("codex"));
        assert_eq!(detect_harness_kind("codex", Some(&cdx)), HarnessKind::Codex);

        let cld = cfg_with("/usr/local/bin/claude", None);
        assert_eq!(detect_harness_kind("my-agent", Some(&cld)), HarnessKind::Claude);

        let custom = cfg_with("my-llm-cli", None);
        assert_eq!(detect_harness_kind("custom", Some(&custom)), HarnessKind::Generic);
    }

    #[test]
    fn shorten_model_label_keeps_final_segment_and_suffix() {
        assert_eq!(shorten_model_label("iqoots/group/deepseek-v4.x"), "deepseek-v4.x");
        assert_eq!(
            shorten_model_label("magpie/iqoots/group/deepseek-v4.x[1m]"),
            "deepseek-v4.x[1m]"
        );
        assert_eq!(shorten_model_label("gpt-5"), "gpt-5");
        assert_eq!(shorten_model_label("  "), "");
    }

    #[test]
    fn parses_frontmatter_and_register_command() {
        let md = "---\nname: review-pr\ndescription: \"审查当前 PR 变更\"\n---\nBody\n";
        assert_eq!(parse_frontmatter_field(md, "name").as_deref(), Some("review-pr"));
        assert_eq!(
            parse_frontmatter_field(md, "description").as_deref(),
            Some("审查当前 PR 变更")
        );

        let ts = r#"
            pi.registerCommand("builtin-header", {
                description: "Toggle Codex-style header",
                handler: () => {}
            });
            pi.registerCommand('pi-subagents-bridge', { description: "Internal bridge" });
        "#;
        let cmds = extract_register_commands_from_source(ts);
        assert_eq!(
            cmds,
            vec![
                (
                    "builtin-header".to_string(),
                    "Toggle Codex-style header".to_string()
                ),
                (
                    "pi-subagents-bridge".to_string(),
                    "Internal bridge".to_string()
                ),
            ]
        );
    }

    #[test]
    fn active_slash_query_tracks_single_token_and_dismissal() {
        assert_eq!(active_slash_query("", 0, false), None);
        assert_eq!(active_slash_query("/", 1, false), Some(""));
        assert_eq!(active_slash_query("/mo", 3, false), Some("mo"));
        assert_eq!(active_slash_query("/mo", 0, false), None);
        assert_eq!(active_slash_query("/model ", 7, false), None);
        assert_eq!(active_slash_query("/model gpt", 10, false), None);
        assert_eq!(active_slash_query("/model\nfoo", 10, false), None);
        assert_eq!(active_slash_query("/mo", 3, true), None);
        assert_eq!(active_slash_query("hello /world", 12, false), None);
    }

    #[test]
    fn filter_slash_commands_ranks_exact_prefix_fuzzy_and_cjk_description() {
        let cmds = vec![
            SlashCommand::builtin("scoped-models", None, "配置快捷切换模型", false),
            SlashCommand::builtin("model", None, "切换模型", false),
            SlashCommand::builtin("models", None, "浏览全部模型", false),
            SlashCommand::builtin("compact", None, "压缩会话上下文", false),
        ];

        let exact = filter_slash_commands(&cmds, "model");
        assert_eq!(exact[0].name, "model");
        assert_eq!(exact[1].name, "models");
        assert_eq!(exact[2].name, "scoped-models");

        let fuzzy = filter_slash_commands(&cmds, "cpt");
        assert_eq!(fuzzy.len(), 1);
        assert_eq!(fuzzy[0].name, "compact");

        let cjk = filter_slash_commands(&cmds, "模型");
        assert_eq!(cjk.len(), 3);
        assert_eq!(cjk[0].name, "scoped-models");
    }

    #[test]
    fn discovers_local_custom_commands_and_skills_in_temp_workspace() {
        let tmp = std::env::temp_dir().join(format!(
            "qcin-harness-disc-{}-{}",
            std::process::id(),
            crate::session::now_millis()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join(".claude/commands/git")).unwrap();
        fs::create_dir_all(tmp.join(".claude/skills/perf-audit")).unwrap();
        fs::write(
            tmp.join(".claude/commands/deploy.md"),
            "---\ndescription: 部署到预发\n---\nDeploy now",
        )
        .unwrap();
        fs::write(
            tmp.join(".claude/commands/git/pr.md"),
            "---\ndescription: 创建 PR\n---\nPR",
        )
        .unwrap();
        fs::write(
            tmp.join(".claude/skills/perf-audit/SKILL.md"),
            "---\nname: perf-audit\ndescription: 性能审计\n---\n",
        )
        .unwrap();

        let mut cmds = Vec::new();
        discover_nested_markdown_commands(
            &tmp.join(".claude/commands"),
            SlashSource::Custom,
            &mut cmds,
        );
        discover_skill_commands(&tmp.join(".claude/skills"), "", &mut cmds);
        let names: Vec<&str> = cmds.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"deploy"));
        assert!(names.contains(&"git:pr"));
        assert!(names.contains(&"perf-audit"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
