use crate::config::ResolvedEndpoint;
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct InstantWorkspace {
    pub slug: String,
    pub title: String,
    pub path: PathBuf,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone)]
pub struct AsyncTitleResult {
    pub title: String,
    pub elapsed_ms: u128,
}

#[derive(Debug, Deserialize)]
struct LlmNamePayload {
    slug: Option<String>,
    title: Option<String>,
}

/// Immediately create a collision-free local session directory (<1ms, zero network I/O)
/// so the Coding Agent PTY can launch with 0ms perceived latency while AI naming runs async.
pub fn create_instant_workspace(
    workspace_dir: &Path,
    prompt: &str,
) -> Result<InstantWorkspace, String> {
    let start = std::time::Instant::now();
    fs::create_dir_all(workspace_dir)
        .map_err(|e| format!("failed to create workspace root {}: {e}", workspace_dir.display()))?;

    let base_slug = fallback_slug(prompt);
    let title = fallback_title(prompt);
    let (final_slug, final_path) = unique_dir_name(workspace_dir, &base_slug);
    fs::create_dir_all(&final_path)
        .map_err(|e| format!("failed to create session dir {}: {e}", final_path.display()))?;

    Ok(InstantWorkspace {
        slug: final_slug,
        title,
        path: final_path,
        elapsed_ms: start.elapsed().as_millis(),
    })
}

/// Request a concise AI-generated session title in the background without blocking PTY startup.
pub fn request_llm_title(
    ep: &ResolvedEndpoint,
    prompt: &str,
    timeout_ms: u64,
) -> Option<AsyncTitleResult> {
    let start = std::time::Instant::now();
    let (_slug, raw_title) = request_llm_name(ep, prompt, timeout_ms)?;
    let clean_title = raw_title.trim().replace('\n', " ");
    if clean_title.is_empty() {
        return None;
    }
    let title: String = clean_title.chars().take(24).collect();
    Some(AsyncTitleResult {
        title,
        elapsed_ms: start.elapsed().as_millis(),
    })
}

fn request_llm_name(ep: &ResolvedEndpoint, prompt: &str, timeout_ms: u64) -> Option<(String, String)> {
    let url = format!("{}/chat/completions", ep.base_url.trim_end_matches('/'));
    let snippet: String = prompt.chars().take(400).collect();

    // Use reasoning_effort="low" + max_tokens=512 so reasoning-only models (e.g. DeepSeek V4.x)
    // don't exhaust max_tokens inside reasoning_content before emitting JSON content.
    let body = json!({
        "model": ep.model,
        "messages": [
            {
                "role": "system",
                "content": "Return ONLY valid JSON: {\"slug\":\"2-3-lowercase-ascii-words\",\"title\":\"简短会话标题(4到12字,与用户输入同语言)\"}. Be ultra-brief, no markdown."
            },
            {
                "role": "user",
                "content": snippet
            }
        ],
        "max_tokens": 512,
        "temperature": 0.2,
        "reasoning_effort": "low"
    });

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(timeout_ms.max(1500)))
        .build();

    let mut req = agent
        .post(&url)
        .set("Content-Type", "application/json");
    if !ep.api_key.is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", ep.api_key));
    }

    let resp = req.send_json(body).ok()?;
    let val: serde_json::Value = resp.into_json().ok()?;
    let content = val
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?
        .as_str()?;

    parse_llm_name(content)
}

fn parse_llm_name(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    // Extract first {...} JSON object even if wrapped in ```json fences
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end > start {
            if let Ok(parsed) = serde_json::from_str::<LlmNamePayload>(&trimmed[start..=end]) {
                let slug = parsed.slug.unwrap_or_default().trim().to_string();
                let title = parsed.title.unwrap_or_default().trim().to_string();
                if !slug.is_empty() || !title.is_empty() {
                    return Some((slug, title));
                }
            }
        }
    }

    // Fallback: two-line `slug: ...` / `title: ...` format
    let mut slug = String::new();
    let mut title = String::new();
    for line in trimmed.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("slug:").or_else(|| l.strip_prefix("Slug:")) {
            slug = v.trim().trim_matches('"').to_string();
        } else if let Some(v) = l.strip_prefix("title:").or_else(|| l.strip_prefix("Title:")) {
            title = v.trim().trim_matches('"').to_string();
        }
    }
    if !slug.is_empty() || !title.is_empty() {
        Some((slug, title))
    } else {
        None
    }
}

pub fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace() || ch == '/')
            && !out.is_empty()
            && !last_dash
        {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

fn fallback_slug(prompt: &str) -> String {
    let words: Vec<String> = prompt
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 2)
        .take(3)
        .map(|w| w.to_ascii_lowercase())
        .collect();
    if !words.is_empty() {
        let candidate = sanitize_slug(&words.join("-"));
        if candidate.len() >= 3 {
            return candidate;
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("task-{}", secs % 100_000)
}

fn fallback_title(prompt: &str) -> String {
    let first = prompt
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("新会话");
    let chars: Vec<char> = first.chars().collect();
    if chars.len() <= 14 {
        first.to_string()
    } else {
        let s: String = chars[..13].iter().collect();
        format!("{s}…")
    }
}

pub fn unique_dir_name(root: &Path, base: &str) -> (String, PathBuf) {
    let candidate = root.join(base);
    if !candidate.exists() {
        return (base.to_string(), candidate);
    }
    for n in 2..=999 {
        let slug = format!("{base}-{n}");
        let p = root.join(&slug);
        if !p.exists() {
            return (slug, p);
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let slug = format!("{base}-{secs}");
    (slug.clone(), root.join(slug))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_json_and_fenced_json() {
        let raw = "```json\n{\"slug\":\"rust-tui\",\"title\":\"Rust双栏工具\"}\n```";
        assert_eq!(
            parse_llm_name(raw),
            Some(("rust-tui".to_string(), "Rust双栏工具".to_string()))
        );
    }

    #[test]
    fn parses_two_line_fallback() {
        let raw = "slug: fix-ble-shim\ntitle: 修复蓝牙驱动";
        assert_eq!(
            parse_llm_name(raw),
            Some(("fix-ble-shim".to_string(), "修复蓝牙驱动".to_string()))
        );
    }

    #[test]
    fn sanitizes_slug_and_avoids_collisions() {
        assert_eq!(sanitize_slug("  Fix_BLE / Shim!! "), "fix-ble-shim");
        let tmp = std::env::temp_dir().join(format!("qcin-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("demo")).unwrap();
        let (slug, _) = unique_dir_name(&tmp, "demo");
        assert_eq!(slug, "demo-2");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn instant_workspace_creates_collision_free_dir_and_truncates_title() {
        let tmp = std::env::temp_dir().join(format!("qcin-instant-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let w1 = create_instant_workspace(&tmp, "refactor rust parser for speed").unwrap();
        assert_eq!(w1.slug, "refactor-rust-parser");
        assert!(w1.path.is_dir());
        assert!(w1.title.ends_with('…'));

        let w2 = create_instant_workspace(&tmp, "refactor rust parser again").unwrap();
        assert_eq!(w2.slug, "refactor-rust-parser-2");
        assert!(w2.path.is_dir());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn fallback_slug_handles_pure_cjk_prompts() {
        let slug = fallback_slug("帮我优化一下侧边栏渲染性能");
        assert!(slug.starts_with("task-"));
        let title = fallback_title("帮我优化一下侧边栏渲染性能");
        assert_eq!(title, "帮我优化一下侧边栏渲染性能");
    }
}
