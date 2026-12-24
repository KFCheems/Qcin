use crate::config::ResolvedEndpoint;
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct NamingResult {
    pub slug: String,
    pub title: String,
    pub path: PathBuf,
    pub used_llm: bool,
    pub elapsed_ms: u128,
}

#[derive(Debug, Deserialize)]
struct LlmNamePayload {
    slug: Option<String>,
    title: Option<String>,
}

/// Generate a collision-free folder name + human-readable session title and create the directory.
pub fn create_named_workspace(
    workspace_dir: &Path,
    prompt: &str,
    endpoint: Option<&ResolvedEndpoint>,
    timeout_ms: u64,
) -> Result<NamingResult, String> {
    let start = std::time::Instant::now();
    fs::create_dir_all(workspace_dir)
        .map_err(|e| format!("failed to create workspace root {}: {e}", workspace_dir.display()))?;

    let mut used_llm = false;
    let mut llm_slug = String::new();
    let mut llm_title = String::new();

    if let Some(ep) = endpoint {
        if let Some((s, t)) = request_llm_name(ep, prompt, timeout_ms) {
            used_llm = true;
            llm_slug = s;
            llm_title = t;
        }
    }

    let clean_slug = sanitize_slug(&llm_slug);
    let base_slug = if clean_slug.is_empty() {
        fallback_slug(prompt)
    } else {
        clean_slug
    };

    let clean_title = llm_title.trim().replace('\n', " ");
    let final_title = if clean_title.is_empty() {
        fallback_title(prompt)
    } else {
        clean_title.chars().take(24).collect()
    };

    let (final_slug, final_path) = unique_dir_name(workspace_dir, &base_slug);
    fs::create_dir_all(&final_path)
        .map_err(|e| format!("failed to create session dir {}: {e}", final_path.display()))?;

    Ok(NamingResult {
        slug: final_slug,
        title: final_title,
        path: final_path,
        used_llm,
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
}
