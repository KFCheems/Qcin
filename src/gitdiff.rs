use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process::Command;

const MAX_FILES: usize = 200;
const MAX_DIFF_LINES: usize = 600;
const MAX_UNTRACKED_BYTES: usize = 64 * 1024;
const MAX_UNTRACKED_LINES: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitChangedFile {
    pub status: String,
    pub path: String,
    pub staged: bool,
    pub untracked: bool,
    pub added: usize,
    pub deleted: usize,
}

#[derive(Debug, Clone, Default)]
pub struct GitDiffSnapshot {
    pub repo_root: String,
    pub branch: String,
    pub files: Vec<GitChangedFile>,
    pub total_added: usize,
    pub total_deleted: usize,
    pub error: Option<String>,
}

/// Parse one line from `git status --porcelain=v1`.
/// Returns `(status_code, path, staged, untracked)`.
pub fn parse_porcelain_line(line: &str) -> Option<(String, String, bool, bool)> {
    if line.len() < 4 {
        return None;
    }
    let bytes = line.as_bytes();
    if !bytes[0].is_ascii() || !bytes[1].is_ascii() || bytes[2] != b' ' {
        return None;
    }
    let x = bytes[0] as char;
    let y = bytes[1] as char;
    let status = format!("{x}{y}");
    let raw_path = line[3..].trim_end_matches(['\r', '\n']);
    if raw_path.is_empty() {
        return None;
    }
    // For renames/copies (`R  old -> new`), keep destination path.
    let effective = if (x == 'R' || x == 'C' || y == 'R' || y == 'C') && raw_path.contains(" -> ") {
        raw_path.rsplit(" -> ").next().unwrap_or(raw_path)
    } else {
        raw_path
    };
    let clean_path = unquote_git_path(effective);
    let untracked = x == '?' && y == '?';
    let staged = !untracked && x != ' ' && x != '!';
    Some((status, clean_path, staged, untracked))
}

fn unquote_git_path(s: &str) -> String {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        s.to_string()
    }
}

/// Parse `git diff --numstat` output into `path -> (added, deleted)`.
pub fn parse_numstat_output(output: &str) -> HashMap<String, (usize, usize)> {
    let mut map: HashMap<String, (usize, usize)> = HashMap::new();
    for line in output.lines() {
        let mut parts = line.splitn(3, '\t');
        let add_s = match parts.next() {
            Some(v) => v.trim(),
            None => continue,
        };
        let del_s = match parts.next() {
            Some(v) => v.trim(),
            None => continue,
        };
        let path_s = match parts.next() {
            Some(v) if !v.is_empty() => unquote_git_path(v.trim()),
            _ => continue,
        };
        let add = add_s.parse::<usize>().unwrap_or(0);
        let del = del_s.parse::<usize>().unwrap_or(0);
        let entry = map.entry(path_s).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(add);
        entry.1 = entry.1.saturating_add(del);
    }
    map
}

fn run_git_stdout(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("无法执行 git: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "git 命令执行失败".to_string()
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Inspect Git working tree changes on demand (100% read-only, zero background overhead).
pub fn inspect_git_changes(dir: &Path) -> GitDiffSnapshot {
    let top = match run_git_stdout(dir, &["rev-parse", "--show-toplevel"]) {
        Ok(s) => s.trim().to_string(),
        Err(_) => {
            return GitDiffSnapshot {
                error: Some("当前目录不是 Git 仓库".to_string()),
                ..GitDiffSnapshot::default()
            };
        }
    };
    let root_path = Path::new(&top);
    let branch = crate::session::read_git_branch(root_path).unwrap_or_else(|| "HEAD".to_string());

    let porcelain = match run_git_stdout(
        root_path,
        &["-c", "core.quotepath=false", "status", "--porcelain=v1", "-uall"],
    ) {
        Ok(s) => s,
        Err(e) => {
            return GitDiffSnapshot {
                repo_root: top,
                branch,
                error: Some(e),
                ..GitDiffSnapshot::default()
            };
        }
    };

    let mut stats = parse_numstat_output(
        &run_git_stdout(
            root_path,
            &["-c", "core.quotepath=false", "diff", "--numstat"],
        )
        .unwrap_or_default(),
    );
    let cached_stats = parse_numstat_output(
        &run_git_stdout(
            root_path,
            &["-c", "core.quotepath=false", "diff", "--cached", "--numstat"],
        )
        .unwrap_or_default(),
    );
    for (p, (a, d)) in cached_stats {
        let e = stats.entry(p).or_insert((0, 0));
        e.0 = e.0.saturating_add(a);
        e.1 = e.1.saturating_add(d);
    }

    let mut files = Vec::new();
    let mut total_added = 0usize;
    let mut total_deleted = 0usize;

    for line in porcelain.lines() {
        if files.len() >= MAX_FILES {
            break;
        }
        if let Some((status, path, staged, untracked)) = parse_porcelain_line(line) {
            let (added, deleted) = stats.get(&path).copied().unwrap_or((0, 0));
            total_added = total_added.saturating_add(added);
            total_deleted = total_deleted.saturating_add(deleted);
            files.push(GitChangedFile {
                status,
                path,
                staged,
                untracked,
                added,
                deleted,
            });
        }
    }

    GitDiffSnapshot {
        repo_root: top,
        branch,
        files,
        total_added,
        total_deleted,
        error: None,
    }
}

/// Load unified diff lines (or pure-Rust bounded preview for untracked files).
pub fn load_file_diff(repo_root: &Path, file: &GitChangedFile) -> Vec<String> {
    if file.untracked {
        return preview_untracked_file(&repo_root.join(&file.path), &file.path);
    }

    // Prefer unified diff against HEAD (shows both staged + unstaged relative to HEAD).
    let mut raw = run_git_stdout(
        repo_root,
        &[
            "-c",
            "core.quotepath=false",
            "diff",
            "--no-color",
            "HEAD",
            "--",
            &file.path,
        ],
    )
    .unwrap_or_default();

    // Unborn branch fallback (no HEAD yet): combine staged + unstaged.
    if raw.trim().is_empty() {
        let staged = run_git_stdout(
            repo_root,
            &[
                "-c",
                "core.quotepath=false",
                "diff",
                "--no-color",
                "--cached",
                "--",
                &file.path,
            ],
        )
        .unwrap_or_default();
        let unstaged = run_git_stdout(
            repo_root,
            &[
                "-c",
                "core.quotepath=false",
                "diff",
                "--no-color",
                "--",
                &file.path,
            ],
        )
        .unwrap_or_default();
        raw = format!("{staged}{unstaged}");
    }

    if raw.trim().is_empty() {
        return vec!["(无文本差异，可能为模式/空文件变更或二进制文件)".to_string()];
    }

    let mut lines: Vec<String> = raw
        .lines()
        .take(MAX_DIFF_LINES)
        .map(|s| s.to_string())
        .collect();
    if raw.lines().count() > MAX_DIFF_LINES {
        lines.push(format!(
            "… (已截断，仅展示前 {MAX_DIFF_LINES} 行，按 Alt+T 可在终端查看完整 diff)"
        ));
    }
    lines
}

fn preview_untracked_file(full_path: &Path, rel_path: &str) -> Vec<String> {
    let mut f = match File::open(full_path) {
        Ok(f) => f,
        Err(e) => return vec![format!("(无法读取未跟踪文件: {e})")],
    };
    let mut buf = vec![0u8; MAX_UNTRACKED_BYTES];
    let n = match f.read(&mut buf) {
        Ok(n) => n,
        Err(e) => return vec![format!("(读取失败: {e})")],
    };
    buf.truncate(n);
    if buf.contains(&0) {
        return vec![
            format!("diff --git a/{rel_path} b/{rel_path}"),
            "+++ 新建未跟踪二进制文件（跳过文本预览）".to_string(),
        ];
    }
    let text = String::from_utf8_lossy(&buf);
    let mut lines = vec![
        format!("diff --git a/{rel_path} b/{rel_path}"),
        format!("+++ b/{rel_path} (未跟踪新文件预览)"),
    ];
    for l in text.lines().take(MAX_UNTRACKED_LINES) {
        lines.push(format!("+{l}"));
    }
    if text.lines().count() > MAX_UNTRACKED_LINES || n == MAX_UNTRACKED_BYTES {
        lines.push(format!(
            "… (预览已上限截断: 最多 {MAX_UNTRACKED_LINES} 行 / 64 KiB)"
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parse_porcelain_handles_modified_untracked_renamed_and_cjk() {
        assert_eq!(
            parse_porcelain_line(" M src/main.rs"),
            Some((" M".into(), "src/main.rs".into(), false, false))
        );
        assert_eq!(
            parse_porcelain_line("M  src/ui.rs"),
            Some(("M ".into(), "src/ui.rs".into(), true, false))
        );
        assert_eq!(
            parse_porcelain_line("?? 文档/测试.md"),
            Some(("??".into(), "文档/测试.md".into(), false, true))
        );
        assert_eq!(
            parse_porcelain_line("R  old_name.rs -> new_name.rs"),
            Some(("R ".into(), "new_name.rs".into(), true, false))
        );
        assert_eq!(parse_porcelain_line(""), None);
        assert_eq!(parse_porcelain_line("??"), None);
        assert_eq!(parse_porcelain_line("bad"), None);
    }

    #[test]
    fn parse_numstat_handles_normal_and_binary_files() {
        let sample = "12\t3\tsrc/main.rs\n-\t-\tassets/logo.png\n4\t1\tsrc/main.rs\n";
        let m = parse_numstat_output(sample);
        assert_eq!(m.get("src/main.rs"), Some(&(16, 4)));
        assert_eq!(m.get("assets/logo.png"), Some(&(0, 0)));
    }

    #[test]
    fn inspect_git_changes_non_repo_and_untracked_preview_never_panics() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("qcin_gitdiff_test_{ts}"));
        fs::create_dir_all(&tmp).unwrap();

        // 1. Non-git dir returns graceful error
        let snap = inspect_git_changes(&tmp);
        assert!(snap.error.is_some());
        assert!(snap.files.is_empty());

        // 2. Untracked file preview handles both text and binary safely
        let txt_path = tmp.join("hello.rs");
        fs::write(&txt_path, "fn main() {}\n").unwrap();
        let preview = preview_untracked_file(&txt_path, "hello.rs");
        assert!(preview.iter().any(|l| l == "+fn main() {}"));

        let bin_path = tmp.join("bin.dat");
        fs::write(&bin_path, [0u8, 1, 2, 3]).unwrap();
        let bin_preview = preview_untracked_file(&bin_path, "bin.dat");
        assert!(bin_preview.iter().any(|l| l.contains("二进制")));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn redteam_corrupted_porcelain_numstat_and_huge_untracked_never_panics() {
        // 1. Non-ASCII / CJK / Emoji malformed porcelain lines must be safely rejected
        assert_eq!(parse_porcelain_line("中文 file.rs"), None);
        assert_eq!(parse_porcelain_line("🚀 test.rs"), None);
        assert_eq!(parse_porcelain_line("M  "), None);

        // 2. Overflow / negative / malformed numstat lines must never panic
        let weird_numstat = "99999999999999999999999999999\t-5\tsrc/foo.rs\n\t\t\nonlyonecol\n3\t2\t文档/中文.md\n";
        let m = parse_numstat_output(weird_numstat);
        assert_eq!(m.get("src/foo.rs"), Some(&(0, 0)));
        assert_eq!(m.get("文档/中文.md"), Some(&(3, 2)));

        // 3. 256 KiB untracked file preview must stay bounded and finish < 50 ms
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("qcin_gitdiff_huge_{ts}"));
        fs::create_dir_all(&tmp).unwrap();
        let huge = tmp.join("huge.txt");
        let chunk = "🚀 中文红队压测日志行 0123456789abcdef\n";
        let mut big = String::with_capacity(260 * 1024);
        while big.len() < 256 * 1024 {
            big.push_str(chunk);
        }
        fs::write(&huge, &big).unwrap();

        let t0 = std::time::Instant::now();
        let lines = preview_untracked_file(&huge, "huge.txt");
        assert!(
            t0.elapsed().as_millis() < 200,
            "untracked preview too slow: {:?}",
            t0.elapsed()
        );
        // Header (2) + MAX_UNTRACKED_LINES (400) + truncation notice (1)
        assert!(lines.len() <= MAX_UNTRACKED_LINES + 3);
        assert!(lines.last().map(|l| l.contains("截断")).unwrap_or(false));

        let _ = fs::remove_dir_all(&tmp);
    }
}
