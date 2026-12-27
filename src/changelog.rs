use std::fmt::Write as _;
use std::sync::OnceLock;

const RAW_CHANGELOG: &str = include_str!("../CHANGELOG.md");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Improved,
    Fixed,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeSection {
    pub kind: ChangeKind,
    pub heading: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogRelease {
    pub version: String,
    pub date: String,
    pub summary: String,
    pub sections: Vec<ChangeSection>,
}

static PARSED_RELEASES: OnceLock<Vec<ChangelogRelease>> = OnceLock::new();

pub fn releases() -> &'static [ChangelogRelease] {
    PARSED_RELEASES
        .get_or_init(|| parse_changelog(RAW_CHANGELOG))
        .as_slice()
}

fn classify_heading(heading: &str) -> ChangeKind {
    let lower = heading.to_ascii_lowercase();
    if heading.contains("新增") || lower.contains("added") {
        ChangeKind::Added
    } else if heading.contains("优化") || lower.contains("improved") || lower.contains("perf") {
        ChangeKind::Improved
    } else if heading.contains("修复") || lower.contains("fixed") {
        ChangeKind::Fixed
    } else {
        ChangeKind::Changed
    }
}

fn parse_release_header(raw: &str) -> (String, String, String) {
    let line = raw.trim();
    let (version, rest) = match line.split_once(char::is_whitespace) {
        Some((v, r)) => (v.trim().to_string(), r.trim()),
        None => (line.to_string(), ""),
    };
    let (date, rest) = if let Some(after_open) = rest.strip_prefix('(') {
        match after_open.split_once(')') {
            Some((d, r)) => (d.trim().to_string(), r.trim()),
            None => (String::new(), rest),
        }
    } else {
        (String::new(), rest)
    };
    let summary = rest
        .strip_prefix('—')
        .or_else(|| rest.strip_prefix("--"))
        .or_else(|| rest.strip_prefix('-'))
        .map(str::trim)
        .unwrap_or(rest)
        .to_string();
    (version, date, summary)
}

pub fn parse_changelog(raw: &str) -> Vec<ChangelogRelease> {
    let mut out = Vec::new();
    let mut cur_rel: Option<ChangelogRelease> = None;
    let mut cur_sec: Option<ChangeSection> = None;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if let Some(header) = line.strip_prefix("## ") {
            if let Some(sec) = cur_sec.take() {
                if let Some(rel) = cur_rel.as_mut() {
                    if !sec.items.is_empty() {
                        rel.sections.push(sec);
                    }
                }
            }
            if let Some(rel) = cur_rel.take() {
                out.push(rel);
            }
            let (version, date, summary) = parse_release_header(header);
            cur_rel = Some(ChangelogRelease {
                version,
                date,
                summary,
                sections: Vec::new(),
            });
            continue;
        }
        if let Some(heading) = line.strip_prefix("### ") {
            if let Some(sec) = cur_sec.take() {
                if let Some(rel) = cur_rel.as_mut() {
                    if !sec.items.is_empty() {
                        rel.sections.push(sec);
                    }
                }
            }
            let h = heading.trim().to_string();
            cur_sec = Some(ChangeSection {
                kind: classify_heading(&h),
                heading: h,
                items: Vec::new(),
            });
            continue;
        }
        if let Some(bullet) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            let item = bullet.trim();
            if item.is_empty() {
                continue;
            }
            if cur_rel.is_some() {
                let sec = cur_sec.get_or_insert_with(|| ChangeSection {
                    kind: ChangeKind::Changed,
                    heading: "变更".to_string(),
                    items: Vec::new(),
                });
                sec.items.push(item.to_string());
            }
        }
    }

    if let Some(sec) = cur_sec.take() {
        if let Some(rel) = cur_rel.as_mut() {
            if !sec.items.is_empty() {
                rel.sections.push(sec);
            }
        }
    }
    if let Some(rel) = cur_rel.take() {
        out.push(rel);
    }

    out
}

pub fn filter_releases<'a>(
    list: &'a [ChangelogRelease],
    query: &str,
) -> Vec<&'a ChangelogRelease> {
    let q = query.trim();
    if q.is_empty() {
        return list.iter().collect();
    }
    list.iter()
        .filter(|rel| {
            crate::session::contains_ascii_ci(&rel.version, q)
                || crate::session::contains_ascii_ci(&rel.date, q)
                || crate::session::contains_ascii_ci(&rel.summary, q)
                || rel.sections.iter().any(|sec| {
                    crate::session::contains_ascii_ci(&sec.heading, q)
                        || sec
                            .items
                            .iter()
                            .any(|it| crate::session::contains_ascii_ci(it, q))
                })
        })
        .collect()
}

pub fn format_release_markdown(rel: &ChangelogRelease) -> String {
    let mut out = String::new();
    let _ = write!(out, "## {}", rel.version);
    if !rel.date.is_empty() {
        let _ = write!(out, " ({})", rel.date);
    }
    if !rel.summary.is_empty() {
        let _ = write!(out, " — {}", rel.summary);
    }
    out.push('\n');
    for sec in &rel.sections {
        let _ = writeln!(out, "### {}", sec.heading);
        for item in &sec.items {
            let _ = writeln!(out, "- {item}");
        }
    }
    out
}

fn normalize_version_tag(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_ascii_lowercase()
}

#[allow(dead_code)]
pub fn extract_release_markdown(raw: &str, tag: &str) -> Option<String> {
    let target = normalize_version_tag(tag);
    let mut capturing = false;
    let mut buf = String::new();
    for line in raw.lines() {
        if let Some(header) = line.trim_start().strip_prefix("## ") {
            if capturing {
                break;
            }
            let ver = header.split_whitespace().next().unwrap_or("");
            if normalize_version_tag(ver) == target {
                capturing = true;
            }
        }
        if capturing {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    if capturing {
        Some(buf.trim_end().to_string())
    } else {
        None
    }
}

pub fn format_cli_changelog(version_filter: Option<&str>, show_all: bool) -> String {
    let all = releases();
    if let Some(ver) = version_filter {
        let target = normalize_version_tag(ver);
        if let Some(rel) = all
            .iter()
            .find(|r| normalize_version_tag(&r.version) == target)
        {
            return format_release_markdown(rel);
        }
        let available: Vec<&str> = all.iter().take(5).map(|r| r.version.as_str()).collect();
        return format!(
            "未找到版本 `{ver}` 的更新日志。最近版本: {}\n",
            available.join(", ")
        );
    }

    let limit = if show_all { all.len() } else { 3.min(all.len()) };
    let mut out = String::new();
    for (idx, rel) in all.iter().take(limit).enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format_release_markdown(rel));
    }
    if !show_all && all.len() > limit {
        let _ = writeln!(
            out,
            "\n提示: 运行 `qcin log --all` 查看全部 {} 个版本，或 `qcin log {}` 查看指定版本。",
            all.len(),
            all.get(1).map(|r| r.version.as_str()).unwrap_or("v0.5.12")
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_changelog_parses_and_includes_current_version() {
        let all = releases();
        assert!(!all.is_empty(), "CHANGELOG.md must contain at least one release");
        assert_eq!(
            all[0].version,
            format!("v{}", env!("CARGO_PKG_VERSION")),
            "Top entry in CHANGELOG.md must match Cargo.toml version"
        );
        assert!(!all[0].sections.is_empty());
    }

    #[test]
    fn parse_changelog_handles_sections_and_filtering() {
        let sample = "\
# Log
## v1.2.0 (2026-12-26) — Fast Engine
### ✨ 新增
- Alt+L open log
### ⚡ 优化
- Zero alloc render
### 🛠 修复
- Fix crash
### ⚠️ 变更
- Rename flag

## v1.1.0 (2026-12-20) - Init
- Initial release
";
        let parsed = parse_changelog(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].version, "v1.2.0");
        assert_eq!(parsed[0].date, "2026-12-26");
        assert_eq!(parsed[0].summary, "Fast Engine");
        assert_eq!(parsed[0].sections.len(), 4);
        assert_eq!(parsed[0].sections[0].kind, ChangeKind::Added);
        assert_eq!(parsed[0].sections[1].kind, ChangeKind::Improved);
        assert_eq!(parsed[0].sections[2].kind, ChangeKind::Fixed);
        assert_eq!(parsed[0].sections[3].kind, ChangeKind::Changed);

        assert_eq!(filter_releases(&parsed, "zero alloc").len(), 1);
        assert_eq!(filter_releases(&parsed, "1.1.0").len(), 1);
        assert_eq!(filter_releases(&parsed, "").len(), 2);
    }

    #[test]
    fn extract_release_markdown_matches_with_or_without_v_prefix() {
        let sample = "## v0.5.13 (2026-12-26) — A\n### ✨ 新增\n- one\n\n## v0.5.12 (2026-12-26) — B\n- two\n";
        let with_v = extract_release_markdown(sample, "v0.5.13").unwrap();
        let no_v = extract_release_markdown(sample, "0.5.13").unwrap();
        assert_eq!(with_v, no_v);
        assert!(with_v.contains("- one"));
        assert!(!with_v.contains("- two"));
        assert!(extract_release_markdown(sample, "9.9.9").is_none());
    }

    #[test]
    fn redteam_changelog_filter_zero_alloc_cjk_and_case_insensitive() {
        let embedded = releases();
        assert!(!embedded.is_empty());
        let kitty_hits = filter_releases(embedded, "KITTY");
        assert!(!kitty_hits.is_empty());
        let cjk_hits = filter_releases(embedded, "零堆分配");
        assert!(!cjk_hits.is_empty());
        assert!(filter_releases(embedded, "___nonexistent_marker___").is_empty());
    }
}
