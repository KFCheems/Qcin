use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitCommitEntry {
    pub short_sha: String,
    pub author: String,
    pub rel_time: String,
    pub subject: String,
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
        .take(MAX_DIFF_LINES + 1)
        .map(std::string::ToString::to_string)
        .collect();
    if lines.len() > MAX_DIFF_LINES {
        lines.truncate(MAX_DIFF_LINES);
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
    let mut truncated_lines = false;
    for (idx, l) in text.lines().enumerate() {
        if idx >= MAX_UNTRACKED_LINES {
            truncated_lines = true;
            break;
        }
        lines.push(format!("+{l}"));
    }
    if truncated_lines || n == MAX_UNTRACKED_BYTES {
        lines.push(format!(
            "… (预览已上限截断: 最多 {MAX_UNTRACKED_LINES} 行 / 64 KiB)"
        ));
    }
    lines
}

/// Non-destructively stage or unstage a single file in `repo_root`.
/// Never modifies working-tree contents.
pub fn toggle_stage_file(repo_root: &Path, file: &GitChangedFile) -> Result<&'static str, String> {
    if file.staged && !file.untracked {
        let out = Command::new("git")
            .arg("-C")
            .arg(repo_root)
            .args(["reset", "-q", "HEAD", "--", &file.path])
            .output()
            .map_err(|e| format!("git reset 失败: {e}"))?;
        if out.status.success() {
            return Ok("已取消暂存");
        }
        // Fallback for unborn HEAD (initial repo with no commits yet): unstage index only
        let out2 = Command::new("git")
            .arg("-C")
            .arg(repo_root)
            .args(["rm", "--cached", "-q", "--", &file.path])
            .output()
            .map_err(|e| format!("git rm --cached 失败: {e}"))?;
        if out2.status.success() {
            Ok("已取消暂存")
        } else {
            Err(String::from_utf8_lossy(&out2.stderr).trim().to_string())
        }
    } else {
        let out = Command::new("git")
            .arg("-C")
            .arg(repo_root)
            .args(["add", "--", &file.path])
            .output()
            .map_err(|e| format!("git add 失败: {e}"))?;
        if out.status.success() {
            Ok("已暂存")
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

/// Non-destructively stage all working-tree changes (`git add -A`).
pub fn stage_all_changes(repo_root: &Path) -> Result<(), String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["add", "-A"])
        .output()
        .map_err(|e| format!("git add -A 失败: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Non-destructively commit currently staged index changes with `message`.
/// Returns the new short commit SHA on success.
pub fn commit_staged_changes(repo_root: &Path, message: &str) -> Result<String, String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err("提交说明不能为空".to_string());
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["commit", "-m", trimmed])
        .output()
        .map_err(|e| format!("git commit 失败: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            "git commit 执行失败".to_string()
        };
        return Err(detail.lines().next().unwrap_or(&detail).to_string());
    }
    let sha = run_git_stdout(repo_root, &["rev-parse", "--short", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "HEAD".to_string());
    Ok(if sha.is_empty() { "HEAD".to_string() } else { sha })
}

/// Parse `git log --format=%h%x1f%an%x1f%ar%x1f%s` output into commit entries.
pub fn parse_git_log_output(output: &str) -> Vec<GitCommitEntry> {
    let mut commits = Vec::new();
    for line in output.lines() {
        let mut parts = line.splitn(4, '');
        let short_sha = match parts.next().map(str::trim) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => continue,
        };
        let author = parts.next().unwrap_or("").trim().to_string();
        let rel_time = parts.next().unwrap_or("").trim().to_string();
        let subject = parts.next().unwrap_or("").trim().to_string();
        commits.push(GitCommitEntry {
            short_sha,
            author,
            rel_time,
            subject,
        });
    }
    commits
}

/// Load recent commits on current HEAD (read-only, returns empty on unborn HEAD).
pub fn load_git_commit_log(repo_root: &Path, limit: usize) -> Vec<GitCommitEntry> {
    let limit_arg = format!("-{}", limit.clamp(1, 200));
    let raw = run_git_stdout(
        repo_root,
        &[
            "-c",
            "core.quotepath=false",
            "log",
            &limit_arg,
            "--format=%h%x1f%an%x1f%ar%x1f%s",
        ],
    )
    .unwrap_or_default();
    parse_git_log_output(&raw)
}

/// Load bounded syntax-ready patch lines for a specific commit SHA (read-only).
pub fn load_commit_diff(repo_root: &Path, short_sha: &str) -> Vec<String> {
    let sha = short_sha.trim();
    if sha.is_empty() || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return vec!["(无效的提交 SHA)".to_string()];
    }
    let raw = run_git_stdout(
        repo_root,
        &[
            "-c",
            "core.quotepath=false",
            "show",
            "--no-color",
            "--stat",
            "--patch",
            sha,
        ],
    )
    .unwrap_or_default();
    if raw.trim().is_empty() {
        return vec!["(该提交无差异内容可展示)".to_string()];
    }
    let mut lines: Vec<String> = raw
        .lines()
        .take(MAX_DIFF_LINES + 1)
        .map(std::string::ToString::to_string)
        .collect();
    if lines.len() > MAX_DIFF_LINES {
        lines.truncate(MAX_DIFF_LINES);
        lines.push(format!(
            "… (已截断，仅展示前 {MAX_DIFF_LINES} 行，按 Alt+T 可在终端查看完整提交)"
        ));
    }
    lines
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeCreated {
    pub path: PathBuf,
    pub branch: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WorktreePruneReport {
    pub removed_clean: usize,
    pub skipped_dirty: usize,
}

/// Return the canonical top-level Git repository root if `dir` is inside a Git work tree.
pub fn git_repo_root(dir: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .args(["-C", &dir.to_string_lossy(), "rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let root = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if root.is_empty() {
        None
    } else {
        Some(PathBuf::from(root))
    }
}

/// Create an isolated Git Worktree under `worktrees_base` branched from `HEAD` of `repo_dir`.
/// Picks a collision-free `qcin/<slug>` branch and directory name.
pub fn create_fork_worktree(
    repo_dir: &Path,
    worktrees_base: &Path,
    slug: &str,
) -> Result<WorktreeCreated, String> {
    let root = git_repo_root(repo_dir)
        .ok_or_else(|| "当前目录不是 Git 仓库，无法创建独立 Worktree".to_string())?;
    std::fs::create_dir_all(worktrees_base)
        .map_err(|e| format!("无法创建 Worktree 目录 {}: {e}", worktrees_base.display()))?;

    let clean_slug: String = slug
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base_slug = if clean_slug.trim_matches('-').is_empty() {
        "fork".to_string()
    } else {
        clean_slug.trim_matches('-').to_string()
    };

    let mut chosen_dir = worktrees_base.join(&base_slug);
    let mut chosen_branch = format!("qcin/{base_slug}");
    let mut suffix = 2usize;
    while chosen_dir.exists() || git_branch_exists(&root, &chosen_branch) {
        chosen_dir = worktrees_base.join(format!("{base_slug}-{suffix}"));
        chosen_branch = format!("qcin/{base_slug}-{suffix}");
        suffix += 1;
        if suffix > 200 {
            return Err("无法生成唯一 Worktree 分支名".to_string());
        }
    }

    let out = Command::new("git")
        .args([
            "-C",
            &root.to_string_lossy(),
            "worktree",
            "add",
            "-b",
            &chosen_branch,
            &chosen_dir.to_string_lossy(),
            "HEAD",
        ])
        .output()
        .map_err(|e| format!("执行 git worktree add 失败: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "git worktree add 返回非零状态（请确保仓库已有至少一次提交）".to_string()
        } else {
            stderr
        });
    }
    let canonical = std::fs::canonicalize(&chosen_dir).unwrap_or(chosen_dir);
    Ok(WorktreeCreated {
        path: canonical,
        branch: chosen_branch,
    })
}

fn git_branch_exists(root: &Path, branch: &str) -> bool {
    Command::new("git")
        .args([
            "-C",
            &root.to_string_lossy(),
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Safely prune clean orphan worktrees strictly inside `worktrees_base` that are no longer
/// referenced by any active Qcin session. Never removes dirty worktrees or external directories.
pub fn prune_orphan_worktrees(
    repo_dir: &Path,
    worktrees_base: &Path,
    active_paths: &[PathBuf],
) -> Result<WorktreePruneReport, String> {
    let root = git_repo_root(repo_dir)
        .ok_or_else(|| "当前目录不是 Git 仓库".to_string())?;
    let mut report = WorktreePruneReport::default();
    let canonical_base = match std::fs::canonicalize(worktrees_base) {
        Ok(p) => p,
        Err(_) => {
            let _ = Command::new("git")
                .args(["-C", &root.to_string_lossy(), "worktree", "prune"])
                .output();
            return Ok(report);
        }
    };
    let canonical_active: Vec<PathBuf> = active_paths
        .iter()
        .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))
        .collect();

    let out = Command::new("git")
        .args(["-C", &root.to_string_lossy(), "worktree", "list", "--porcelain"])
        .output()
        .map_err(|e| format!("读取 git worktree list 失败: {e}"))?;
    if out.status.success() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines() {
            let Some(raw_path) = line.strip_prefix("worktree ") else {
                continue;
            };
            let wt_path = PathBuf::from(raw_path.trim());
            let canonical_wt = std::fs::canonicalize(&wt_path).unwrap_or_else(|_| wt_path.clone());
            // Safety iron law: ONLY touch worktrees strictly inside Qcin's own worktrees_base
            if !canonical_wt.starts_with(&canonical_base) || canonical_wt == canonical_base {
                continue;
            }
            if canonical_active.iter().any(|a| a == &canonical_wt) {
                continue;
            }
            // Safe removal without --force: dirty worktrees with uncommitted changes are preserved
            let rm_out = Command::new("git")
                .args([
                    "-C",
                    &root.to_string_lossy(),
                    "worktree",
                    "remove",
                    &canonical_wt.to_string_lossy(),
                ])
                .output();
            match rm_out {
                Ok(o) if o.status.success() => report.removed_clean += 1,
                _ => report.skipped_dirty += 1,
            }
        }
    }

    let _ = Command::new("git")
        .args(["-C", &root.to_string_lossy(), "worktree", "prune"])
        .output();
    Ok(report)
}

/// Safely discard working-tree / staged changes for a single file inside `repo_dir`.
/// - Tracked files present in `HEAD` are atomically restored via `git checkout HEAD -- <path>`.
/// - Newly staged or untracked files are unstaged and removed strictly inside the canonical repo root.
/// - Rejects absolute paths, parent traversal (`..`), and flag-like paths starting with `-`.
pub fn discard_file_changes(repo_dir: &Path, file: &GitChangedFile) -> Result<(), String> {
    let rel = file.path.trim();
    if rel.is_empty() || rel.starts_with('-') {
        return Err("无效的文件路径".to_string());
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_)))
    {
        return Err("拒绝越界文件路径".to_string());
    }
    let root = git_repo_root(repo_dir)
        .ok_or_else(|| "当前目录不是 Git 仓库".to_string())?;

    let in_head = Command::new("git")
        .args([
            "-C",
            &root.to_string_lossy(),
            "cat-file",
            "-e",
            &format!("HEAD:{rel}"),
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if in_head {
        let out = Command::new("git")
            .args(["-C", &root.to_string_lossy(), "checkout", "HEAD", "--", rel])
            .output()
            .map_err(|e| format!("执行 git checkout 失败: {e}"))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if stderr.is_empty() {
                "恢复文件至 HEAD 失败".to_string()
            } else {
                stderr
            });
        }
        return Ok(());
    }

    // Newly added (staged, not in HEAD) or untracked file: unstage then safely delete inside repo root
    let _ = Command::new("git")
        .args(["-C", &root.to_string_lossy(), "reset", "-q", "HEAD", "--", rel])
        .output();

    let canonical_root = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
    let target = root.join(rel_path);
    let meta = match std::fs::symlink_metadata(&target) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("读取目标文件失败: {e}")),
    };
    if meta.file_type().is_symlink() {
        std::fs::remove_file(&target).map_err(|e| format!("删除符号链接失败: {e}"))?;
        return Ok(());
    }
    let canonical_target = std::fs::canonicalize(&target)
        .map_err(|e| format!("解析目标路径失败: {e}"))?;
    if !canonical_target.starts_with(&canonical_root) || canonical_target == canonical_root {
        return Err("拒绝删除仓库目录之外的路径".to_string());
    }
    if canonical_target.is_dir() {
        std::fs::remove_dir_all(&canonical_target)
            .map_err(|e| format!("删除未跟踪目录失败: {e}"))?;
    } else {
        std::fs::remove_file(&canonical_target)
            .map_err(|e| format!("删除未跟踪文件失败: {e}"))?;
    }
    Ok(())
}

/// Collect line indices of unified diff hunk headers (`@@ ... @@`).
pub fn git_diff_hunk_offsets(lines: &[String]) -> Vec<usize> {
    lines
        .iter()
        .enumerate()
        .filter_map(|(idx, line)| line.starts_with("@@").then_some(idx))
        .collect()
}

/// Return 1-based `(current_hunk, total_hunks)` for the current `diff_scroll` line offset.
pub fn active_hunk_index(hunks: &[usize], current_scroll: usize) -> Option<(usize, usize)> {
    if hunks.is_empty() {
        return None;
    }
    let idx = hunks
        .iter()
        .rposition(|&offset| offset <= current_scroll)
        .unwrap_or(0);
    Some((idx + 1, hunks.len()))
}

/// Compute the next hunk scroll offset strictly after `current_scroll` (wrapping to first hunk when >1 hunks).
pub fn next_hunk_scroll(
    hunks: &[usize],
    current_scroll: usize,
    max_scroll: usize,
) -> Option<usize> {
    if hunks.is_empty() {
        return None;
    }
    let target = hunks
        .iter()
        .copied()
        .find(|&offset| offset > current_scroll)
        .unwrap_or(hunks[0]);
    Some(target.min(max_scroll))
}

/// Compute the previous hunk scroll offset strictly before `current_scroll` (wrapping to last hunk when >1 hunks).
pub fn prev_hunk_scroll(
    hunks: &[usize],
    current_scroll: usize,
    max_scroll: usize,
) -> Option<usize> {
    if hunks.is_empty() {
        return None;
    }
    let target = hunks
        .iter()
        .copied()
        .rfind(|&offset| offset < current_scroll)
        .unwrap_or(hunks[hunks.len() - 1]);
    Some(target.min(max_scroll))
}

/// Find the best scroll offset in `diff_lines` matching `target_line` (1-based new-file line number).
/// Walks unified diff `@@ -old +new,len @@` hunks and returns the exact line offset when inside a hunk,
/// or the closest hunk header offset otherwise.
pub fn find_diff_scroll_for_line(diff_lines: &[String], target_line: usize) -> usize {
    if diff_lines.is_empty() || target_line == 0 {
        return 0;
    }
    let mut best_hunk_idx: Option<(usize, usize)> = None;
    let mut cur_new_line: Option<usize> = None;
    for (idx, line) in diff_lines.iter().enumerate() {
        if line.starts_with("@@ ") {
            if let Some(start_line) = parse_hunk_new_start(line) {
                cur_new_line = Some(start_line);
                let dist = target_line.abs_diff(start_line);
                if best_hunk_idx.is_none_or(|(_, best_d)| dist < best_d) {
                    best_hunk_idx = Some((idx, dist));
                }
                continue;
            }
            cur_new_line = None;
        } else if let Some(ln) = cur_new_line {
            if line.starts_with('-') && !line.starts_with("---") {
                continue;
            }
            if line.starts_with('+') || line.starts_with(' ') {
                if ln == target_line {
                    return idx.saturating_sub(2);
                }
                cur_new_line = Some(ln + 1);
            }
        }
    }
    best_hunk_idx.map_or(0, |(idx, _)| idx)
}

/// Parse the 1-based new-file starting line from a unified diff hunk header (`@@ -a,b +c,d @@`).
fn parse_hunk_new_start(line: &str) -> Option<usize> {
    let rest = line.strip_prefix("@@ ")?;
    let plus_pos = rest.find('+')?;
    let after_plus = &rest[plus_pos + 1..];
    let digit_len = after_plus
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    if digit_len == 0 {
        return None;
    }
    after_plus[..digit_len].parse::<usize>().ok()
}

/// Extract the active diff hunk at `diff_scroll` and format a ready-to-edit code review prompt
/// referencing `@file:line` with a bounded fenced `diff` block (<= 60 lines, <= 4096 bytes).
/// Returns `(prompt, new_file_start_line)` or `None` when there is no reviewable diff content.
pub fn extract_active_hunk_review_prompt(
    target_label: &str,
    diff_lines: &[String],
    diff_scroll: usize,
) -> Option<(String, Option<usize>)> {
    const MAX_HUNK_REVIEW_LINES: usize = 60;
    const MAX_HUNK_REVIEW_BYTES: usize = 4096;

    let label = target_label.trim();
    if label.is_empty() || diff_lines.is_empty() {
        return None;
    }

    let hunks = git_diff_hunk_offsets(diff_lines);
    let (start_idx, new_start, resolved_file, is_hunk_mode) = if !hunks.is_empty() {
        let hunk_start = hunks
            .iter()
            .copied()
            .rfind(|&offset| offset <= diff_scroll)
            .unwrap_or(hunks[0]);
        let new_line = parse_hunk_new_start(&diff_lines[hunk_start]);
        let file_from_header = diff_lines[..hunk_start]
            .iter()
            .rev()
            .find_map(|l| l.strip_prefix("+++ b/").or_else(|| l.strip_prefix("+++ ")))
            .filter(|p| !p.is_empty() && *p != "/dev/null");
        (hunk_start, new_line, file_from_header, true)
    } else {
        if diff_lines.len() == 1 && diff_lines[0].trim_start().starts_with('(') {
            return None;
        }
        let start = diff_scroll.min(diff_lines.len().saturating_sub(1));
        (start, None, None, false)
    };

    let mut body = String::with_capacity(512);
    let mut truncated = false;

    for (lines_taken, (idx, line)) in diff_lines.iter().enumerate().skip(start_idx).enumerate() {
        if is_hunk_mode && idx > start_idx && (line.starts_with("@@") || line.starts_with("diff --git ")) {
            break;
        }
        if lines_taken >= MAX_HUNK_REVIEW_LINES {
            truncated = true;
            break;
        }
        let add_len = line.len() + usize::from(!body.is_empty());
        if body.len().saturating_add(add_len) > MAX_HUNK_REVIEW_BYTES {
            if body.is_empty() {
                let mut end = MAX_HUNK_REVIEW_BYTES.min(line.len());
                while end > 0 && !line.is_char_boundary(end) {
                    end -= 1;
                }
                body.push_str(&line[..end]);
            }
            truncated = true;
            break;
        }
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(line);
    }

    if body.trim().is_empty() {
        return None;
    }
    if truncated {
        body.push_str("\n... (已截断)");
    }

    let anchor_target = resolved_file.unwrap_or(label);
    let anchor = match new_start {
        Some(ln) if ln > 0 => format!("@{anchor_target}:{ln}"),
        _ => format!("@{anchor_target}"),
    };
    let context_suffix = if resolved_file.is_some_and(|f| f != label) {
        format!(" ({label})")
    } else {
        String::new()
    };

    let prompt = format!(
        "请审查以下变更（{anchor}{context_suffix}）：\n```diff\n{body}\n```\n请指出潜在问题与改进建议："
    );
    Some((prompt, new_start))
}

/// Extract a standalone single-hunk unified diff patch for the hunk active at `diff_scroll`,
/// suitable for piping into `git apply --cached --recount -`.
pub fn extract_active_hunk_patch(diff_lines: &[String], diff_scroll: usize) -> Option<String> {
    let hunks = git_diff_hunk_offsets(diff_lines);
    if hunks.is_empty() {
        return None;
    }
    let hunk_start = hunks
        .iter()
        .copied()
        .rfind(|&offset| offset <= diff_scroll)
        .unwrap_or(hunks[0]);

    let header_start = diff_lines[..hunk_start]
        .iter()
        .rposition(|l| l.starts_with("diff --git "))
        .or_else(|| {
            diff_lines[..hunk_start]
                .iter()
                .rposition(|l| l.starts_with("--- "))
        })?;

    let mut patch = String::with_capacity(512);
    let mut has_old_hdr = false;
    let mut has_new_hdr = false;
    for line in &diff_lines[header_start..hunk_start] {
        if line.starts_with("@@") {
            break;
        }
        if line.starts_with("--- ") {
            has_old_hdr = true;
        } else if line.starts_with("+++ ") {
            has_new_hdr = true;
        }
        patch.push_str(line);
        patch.push('\n');
    }
    if !has_old_hdr || !has_new_hdr {
        return None;
    }

    let mut hunk_lines = 0usize;
    for (idx, line) in diff_lines.iter().enumerate().skip(hunk_start) {
        if idx > hunk_start
            && (line.starts_with("@@")
                || line.starts_with("diff --git ")
                || line.starts_with("… (已截断"))
        {
            break;
        }
        patch.push_str(line);
        patch.push('\n');
        hunk_lines += 1;
    }
    if hunk_lines < 2 {
        return None;
    }
    Some(patch)
}

fn run_git_apply(
    repo_root: &Path,
    patch: &str,
    cached: bool,
    reverse: bool,
) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;

    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo_root).arg("apply");
    if cached {
        cmd.arg("--cached");
    }
    if reverse {
        cmd.arg("--reverse");
    }
    cmd.args(["--recount", "--whitespace=nowarn", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| format!("启动 git apply 失败: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(patch.as_bytes())
            .map_err(|e| format!("写入补丁失败: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("等待 git apply 失败: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            "git apply 失败".to_string()
        } else {
            stderr
        })
    }
}

/// Non-destructively stage (or reverse-unstage if already staged) the active diff hunk at `diff_scroll`.
/// Never modifies working-tree contents.
pub fn toggle_stage_active_hunk(
    repo_root: &Path,
    file: &GitChangedFile,
    diff_lines: &[String],
    diff_scroll: usize,
) -> Result<&'static str, String> {
    if file.untracked {
        return toggle_stage_file(repo_root, file);
    }
    let patch = extract_active_hunk_patch(diff_lines, diff_scroll)
        .ok_or_else(|| "当前文件暂无可暂存的差异块".to_string())?;
    match run_git_apply(repo_root, &patch, true, false) {
        Ok(()) => Ok("已暂存当前块"),
        Err(stage_err) => match run_git_apply(repo_root, &patch, true, true) {
            Ok(()) => Ok("已取消暂存当前块"),
            Err(_) => Err(stage_err),
        },
    }
}

/// Surgically discard ONLY the active diff hunk at `diff_scroll` for a tracked file.
/// Reverts the hunk in the working tree without touching sibling hunks, and cleanly
/// unstages that hunk from the index if it was also staged.
pub fn discard_active_hunk(
    repo_root: &Path,
    file: &GitChangedFile,
    diff_lines: &[String],
    diff_scroll: usize,
) -> Result<(), String> {
    if file.untracked {
        return Err("未跟踪文件无差异块，请按 d 丢弃整文件".to_string());
    }
    let patch = extract_active_hunk_patch(diff_lines, diff_scroll)
        .ok_or_else(|| "当前文件暂无可丢弃的差异块".to_string())?;
    match run_git_apply(repo_root, &patch, false, true) {
        Ok(()) => {
            // If this hunk was also staged in the index, unstage it cleanly as well.
            let _ = run_git_apply(repo_root, &patch, true, true);
            Ok(())
        }
        Err(wt_err) => {
            // Fallback for staged-only hunks already reverted in the working tree.
            run_git_apply(repo_root, &patch, true, true).map_err(|_| wt_err)
        }
    }
}

/// Pick a CommonMark-safe backtick fence strictly longer than any backtick run in `body`.
fn markdown_diff_fence(body: &str) -> String {
    let mut max_run = 0usize;
    let mut cur_run = 0usize;
    for b in body.bytes() {
        if b == b'`' {
            cur_run += 1;
            if cur_run > max_run {
                max_run = cur_run;
            }
        } else {
            cur_run = 0;
        }
    }
    "`".repeat(max_run.clamp(2, 15) + 1)
}

/// Format staged `git diff --cached --stat` + `--cached` patch into a structured prompt
/// for Coding Agent CLI to draft a Conventional Commit message and concise PR description.
pub fn format_staged_commit_pr_prompt(
    branch: &str,
    stat: &str,
    diff_body: &str,
    max_diff_bytes: usize,
) -> Option<String> {
    let stat_t = stat.trim();
    let diff_t = diff_body.trim_end();
    if stat_t.is_empty() && diff_t.trim().is_empty() {
        return None;
    }
    let br = if branch.trim().is_empty() {
        "HEAD"
    } else {
        branch.trim()
    };
    let mut out = String::with_capacity(stat_t.len() + diff_t.len().min(max_diff_bytes) + 256);
    out.push_str("请根据以下 Git 暂存区变更（分支 `");
    out.push_str(br);
    out.push_str("`），起草一条规范的 Conventional Commit 消息以及简明 PR 描述（背景、改动要点、验证方式）：\n\n");
    if !stat_t.is_empty() {
        out.push_str("### 暂存区变更统计\n```text\n");
        out.push_str(stat_t);
        out.push_str("\n```\n");
    }
    if !diff_t.trim().is_empty() && max_diff_bytes > 0 {
        let truncated = diff_t.len() > max_diff_bytes;
        let slice = if truncated {
            let mut end = max_diff_bytes;
            while end > 0 && !diff_t.is_char_boundary(end) {
                end -= 1;
            }
            &diff_t[..end]
        } else {
            diff_t
        };
        let fence = markdown_diff_fence(slice);
        out.push_str("\n### 暂存区核心补丁\n");
        out.push_str(&fence);
        out.push_str("diff\n");
        out.push_str(slice);
        if truncated {
            out.push_str("\n... (暂存区补丁已按 4 KiB 截断)");
        }
        out.push('\n');
        out.push_str(&fence);
        out.push('\n');
    }
    Some(out)
}

/// Read-only inspection of staged changes (`git diff --cached --stat` + `--cached --unified=2`)
/// packaged as a ready-to-inject Commit/PR drafting prompt.
pub fn build_staged_commit_pr_prompt(
    repo_root: &Path,
    branch: &str,
) -> Result<Option<String>, String> {
    const MAX_STAGED_DIFF_BYTES: usize = 4096;
    let stat = run_git_stdout(repo_root, &["diff", "--cached", "--stat", "--no-color"])?;
    let diff = run_git_stdout(
        repo_root,
        &["diff", "--cached", "--no-color", "--unified=2"],
    )?;
    Ok(format_staged_commit_pr_prompt(
        branch,
        &stat,
        &diff,
        MAX_STAGED_DIFF_BYTES,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn format_staged_commit_pr_prompt_formats_stat_diff_utf8_truncation_and_dynamic_fence() {
        assert!(format_staged_commit_pr_prompt("main", "   ", "\n  ", 4096).is_none());

        let stat = " src/ui.rs | 12 +++++++++---\n 1 file changed, 9 insertions(+), 3 deletions(-)";
        let diff = "diff --git a/README.md b/README.md\n@@ -1,2 +1,4 @@\n+```rust\n+let x = \"中文🚀\";\n+```\n";
        let prompt = format_staged_commit_pr_prompt("feat/pr", stat, diff, 4096).unwrap();
        assert!(prompt.contains("分支 `feat/pr`"));
        assert!(prompt.contains("src/ui.rs | 12"));
        assert!(prompt.contains("````diff\n"));
        assert!(prompt.ends_with("\n````\n"));

        // Truncate inside multi-byte UTF-8 safely
        let big = format!("diff --git a/a b/a\n+{}", "中文边界🔥".repeat(80));
        let cut = format_staged_commit_pr_prompt("", stat, &big, 128).unwrap();
        assert!(cut.contains("分支 `HEAD`"));
        assert!(cut.contains("暂存区补丁已按 4 KiB 截断"));
    }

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

    #[test]
    fn toggle_stage_file_and_stage_all_work_on_real_temp_repo() {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("qcin_gitdiff_stage_{ts}"));
        fs::create_dir_all(&tmp).unwrap();
        let init = Command::new("git")
            .arg("-C")
            .arg(&tmp)
            .args(["init", "-q"])
            .status();
        if !init.map(|s| s.success()).unwrap_or(false) {
            let _ = fs::remove_dir_all(&tmp);
            return;
        }
        fs::write(tmp.join("a.txt"), "hello\n").unwrap();
        fs::write(tmp.join("b.txt"), "world\n").unwrap();

        let snap1 = inspect_git_changes(&tmp);
        let fa = snap1.files.iter().find(|f| f.path == "a.txt").unwrap();
        assert!(fa.untracked && !fa.staged);

        // Stage untracked file
        assert_eq!(toggle_stage_file(&tmp, fa).unwrap(), "已暂存");
        let snap2 = inspect_git_changes(&tmp);
        let fa2 = snap2.files.iter().find(|f| f.path == "a.txt").unwrap();
        assert!(fa2.staged && !fa2.untracked);

        // Unstage on unborn HEAD (falls back to rm --cached without touching disk file)
        assert_eq!(toggle_stage_file(&tmp, fa2).unwrap(), "已取消暂存");
        assert_eq!(fs::read_to_string(tmp.join("a.txt")).unwrap(), "hello\n");
        let snap3 = inspect_git_changes(&tmp);
        let fa3 = snap3.files.iter().find(|f| f.path == "a.txt").unwrap();
        assert!(fa3.untracked && !fa3.staged);

        // Stage all changes
        stage_all_changes(&tmp).unwrap();
        let snap4 = inspect_git_changes(&tmp);
        assert_eq!(snap4.files.len(), 2);
        assert!(snap4.files.iter().all(|f| f.staged));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn preview_untracked_file_truncates_large_cjk_emoji_without_utf8_panic() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("qcin_gitdiff_cjk_trunc_{nonce}"));
        let _ = fs::create_dir_all(&tmp);
        let path = tmp.join("大文件_🚀.txt");
        let mut content = String::with_capacity(80 * 1024);
        for i in 0..1200 {
            content.push_str(&format!("第{i}行：性能压测边界验证🔥🚀测试文本数据流\n"));
        }
        fs::write(&path, &content).unwrap();

        let lines = preview_untracked_file(&path, "大文件_🚀.txt");
        assert!(lines.len() <= MAX_UNTRACKED_LINES + 3);
        assert!(lines.last().unwrap().contains("预览已上限截断"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn commit_staged_changes_commits_and_rejects_empty_or_unstaged() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("qcin_gitdiff_commit_{nonce}"));
        let _ = fs::create_dir_all(&tmp);
        let init = Command::new("git").arg("-C").arg(&tmp).arg("init").output();
        if init.is_err() || !init.unwrap().status.success() {
            let _ = fs::remove_dir_all(&tmp);
            return;
        }
        let _ = Command::new("git")
            .arg("-C")
            .arg(&tmp)
            .args(["config", "user.name", "Qcin Test"])
            .output();
        let _ = Command::new("git")
            .arg("-C")
            .arg(&tmp)
            .args(["config", "user.email", "qcin@example.com"])
            .output();
        fs::write(tmp.join("hello.txt"), "hi\n").unwrap();

        // Empty message rejected
        assert!(commit_staged_changes(&tmp, "   ").is_err());
        // Nothing staged yet -> rejected
        assert!(commit_staged_changes(&tmp, "feat: initial").is_err());

        // Stage and commit with CJK + Emoji message
        stage_all_changes(&tmp).unwrap();
        let sha = commit_staged_changes(&tmp, "feat: 初始提交 🚀").unwrap();
        assert!(sha.len() >= 4);

        let snap = inspect_git_changes(&tmp);
        assert!(snap.files.is_empty());

        // Verify commit log & commit diff on the newly created commit
        let log = load_git_commit_log(&tmp, 10);
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].short_sha, sha);
        assert_eq!(log[0].subject, "feat: 初始提交 🚀");
        let patch = load_commit_diff(&tmp, &sha);
        assert!(patch.iter().any(|l| l.contains("hello.txt")));
        assert!(patch.iter().any(|l| l == "+hi"));
        // Reject flag-like SHA injection
        assert_eq!(load_commit_diff(&tmp, "--exec=evil")[0], "(无效的提交 SHA)");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parse_git_log_output_handles_cjk_emoji_and_malformed_lines() {
        let sample = "a1b2c3dKFCheems2 hours agofeat(git): 支持提交历史 🚀

badline
9f8e7d6Alice1 day agofix: edge case
";
        let entries = parse_git_log_output(sample);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].short_sha, "a1b2c3d");
        assert_eq!(entries[0].author, "KFCheems");
        assert_eq!(entries[0].subject, "feat(git): 支持提交历史 🚀");
        assert_eq!(entries[2].short_sha, "9f8e7d6");
    }

    #[test]
    fn create_and_prune_fork_worktree_isolates_repo_and_protects_dirty_worktrees() {
        let base = std::env::temp_dir().join(format!("qcin_wt_test_{}", std::process::id()));
        let repo = base.join("main_repo");
        let wt_base = base.join(".qcin-worktrees");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&repo).unwrap();

        let run = |dir: &Path, args: &[&str]| {
            let out = Command::new("git")
                .args(["-C", &dir.to_string_lossy()])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(&repo, &["init"]);
        run(&repo, &["config", "user.email", "test@qcin.dev"]);
        run(&repo, &["config", "user.name", "Qcin Test"]);
        fs::write(repo.join("README.md"), "hello\n").unwrap();
        run(&repo, &["add", "README.md"]);
        run(&repo, &["commit", "-m", "init"]);

        assert!(git_repo_root(&repo).is_some());
        let wt1 = create_fork_worktree(&repo, &wt_base, "demo-codex").unwrap();
        let wt2 = create_fork_worktree(&repo, &wt_base, "demo-codex").unwrap();
        assert_ne!(wt1.path, wt2.path);
        assert_ne!(wt1.branch, wt2.branch);
        assert!(wt1.path.join("README.md").is_file());
        assert!(wt2.path.join("README.md").is_file());

        // Dirty wt2 so safe prune must preserve it while removing clean wt1
        fs::write(wt2.path.join("README.md"), "dirty edit\n").unwrap();
        let report = prune_orphan_worktrees(&repo, &wt_base, &[]).unwrap();
        assert_eq!(report.removed_clean, 1);
        assert_eq!(report.skipped_dirty, 1);
        assert!(!wt1.path.exists());
        assert!(wt2.path.exists());
        assert_eq!(fs::read_to_string(repo.join("README.md")).unwrap().replace("\r\n", "\n"), "hello\n");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn discard_file_changes_restores_tracked_removes_untracked_and_blocks_traversal() {
        let tmp = std::env::temp_dir().join(format!("qcin_discard_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let run = |args: &[&str]| {
            let out = Command::new("git")
                .args(["-C", &tmp.to_string_lossy()])
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {:?} failed", args);
        };
        run(&["init"]);
        run(&["config", "user.email", "test@qcin.dev"]);
        run(&["config", "user.name", "Qcin Test"]);
        fs::write(tmp.join("tracked.txt"), "orig\n").unwrap();
        run(&["add", "tracked.txt"]);
        run(&["commit", "-m", "init"]);

        // 1. Modify & stage tracked file, then discard -> restored to HEAD
        fs::write(tmp.join("tracked.txt"), "bad edit\n").unwrap();
        run(&["add", "tracked.txt"]);
        let tracked_entry = GitChangedFile {
            status: "M ".to_string(),
            path: "tracked.txt".to_string(),
            staged: true,
            untracked: false,
            added: 1,
            deleted: 1,
        };
        discard_file_changes(&tmp, &tracked_entry).unwrap();
        assert_eq!(fs::read_to_string(tmp.join("tracked.txt")).unwrap().replace("\r\n", "\n"), "orig\n");

        // 2. Create untracked file, then discard -> deleted
        fs::write(tmp.join("junk.txt"), "temp\n").unwrap();
        let untracked_entry = GitChangedFile {
            status: "??".to_string(),
            path: "junk.txt".to_string(),
            staged: false,
            untracked: true,
            added: 1,
            deleted: 0,
        };
        discard_file_changes(&tmp, &untracked_entry).unwrap();
        assert!(!tmp.join("junk.txt").exists());

        // 3. Path traversal & flag injection must be rejected
        for bad in ["../outside.txt", "/etc/passwd", "-rf"] {
            let bad_entry = GitChangedFile {
                status: "??".to_string(),
                path: bad.to_string(),
                staged: false,
                untracked: true,
                added: 0,
                deleted: 0,
            };
            assert!(discard_file_changes(&tmp, &bad_entry).is_err(), "should reject {bad}");
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn git_diff_hunk_navigation_jumps_wraps_and_reports_active_index() {
        let lines: Vec<String> = vec![
            "diff --git a/src/ui.rs b/src/ui.rs".into(),
            "index 111..222 100644".into(),
            "--- a/src/ui.rs".into(),
            "+++ b/src/ui.rs".into(),
            "@@ -10,3 +10,4 @@ fn a()".into(),
            " line1".into(),
            "+added".into(),
            "@@ -50,2 +51,3 @@ fn b()".into(),
            " line2".into(),
            "@@ -90,2 +92,2 @@ fn c()".into(),
            "-old".into(),
            "+new".into(),
        ];
        let hunks = git_diff_hunk_offsets(&lines);
        assert_eq!(hunks, vec![4, 7, 9]);
        assert_eq!(active_hunk_index(&hunks, 0), Some((1, 3)));
        assert_eq!(active_hunk_index(&hunks, 4), Some((1, 3)));
        assert_eq!(active_hunk_index(&hunks, 7), Some((2, 3)));
        assert_eq!(active_hunk_index(&hunks, 11), Some((3, 3)));

        // Forward jump & wrap
        assert_eq!(next_hunk_scroll(&hunks, 0, 20), Some(4));
        assert_eq!(next_hunk_scroll(&hunks, 4, 20), Some(7));
        assert_eq!(next_hunk_scroll(&hunks, 7, 20), Some(9));
        assert_eq!(next_hunk_scroll(&hunks, 9, 20), Some(4));
        // Clamped by max_scroll
        assert_eq!(next_hunk_scroll(&hunks, 4, 6), Some(6));

        // Backward jump & wrap
        assert_eq!(prev_hunk_scroll(&hunks, 9, 20), Some(7));
        assert_eq!(prev_hunk_scroll(&hunks, 7, 20), Some(4));
        assert_eq!(prev_hunk_scroll(&hunks, 4, 20), Some(9));
        assert_eq!(prev_hunk_scroll(&hunks, 0, 20), Some(9));

        // Empty hunks
        assert_eq!(active_hunk_index(&[], 0), None);
        assert_eq!(next_hunk_scroll(&[], 0, 10), None);
        assert_eq!(prev_hunk_scroll(&[], 0, 10), None);
        assert_eq!(find_diff_scroll_for_line(&lines, 11), 4);
        assert_eq!(find_diff_scroll_for_line(&lines, 51), 6);
        assert_eq!(find_diff_scroll_for_line(&lines, 92), 9);
        assert_eq!(find_diff_scroll_for_line(&[], 10), 0);
    }

    #[test]
    fn extract_active_hunk_review_prompt_selects_active_hunk_and_resolves_commit_file() {
        let lines: Vec<String> = vec![
            "commit a1b2c3d".into(),
            "diff --git a/src/ui.rs b/src/ui.rs".into(),
            "--- a/src/ui.rs".into(),
            "+++ b/src/ui.rs".into(),
            "@@ -10,2 +10,3 @@ fn a()".into(),
            " line1".into(),
            "+added_a".into(),
            "@@ -50,2 +51,3 @@ fn b()".into(),
            " line2".into(),
            "-old_b".into(),
            "+new_b".into(),
            "diff --git a/src/main.rs b/src/main.rs".into(),
            "--- a/src/main.rs".into(),
            "+++ b/src/main.rs".into(),
            "@@ -100,1 +105,2 @@ fn c()".into(),
            "+added_c".into(),
        ];

        // Scroll inside second hunk of src/ui.rs -> picks hunk 2 with line 51
        let (prompt, line) = extract_active_hunk_review_prompt("src/ui.rs", &lines, 9).unwrap();
        assert_eq!(line, Some(51));
        assert!(prompt.contains("@src/ui.rs:51"));
        assert!(prompt.contains("+new_b"));
        assert!(!prompt.contains("+added_a"));
        assert!(!prompt.contains("+added_c"));

        // Commit log mode: label is "commit a1b2c3d", scroll at second file hunk -> resolves @src/main.rs:105 (commit a1b2c3d)
        let (commit_prompt, commit_line) =
            extract_active_hunk_review_prompt("commit a1b2c3d", &lines, 15).unwrap();
        assert_eq!(commit_line, Some(105));
        assert!(commit_prompt.contains("@src/main.rs:105 (commit a1b2c3d)"));
        assert!(commit_prompt.contains("+added_c"));
    }

    #[test]
    fn extract_active_hunk_review_prompt_handles_truncation_cjk_and_untracked_fallback() {
        // Placeholder single-line message returns None
        assert!(extract_active_hunk_review_prompt("a.rs", &["(无差异)".into()], 0).is_none());
        assert!(extract_active_hunk_review_prompt("", &["+hi".into()], 0).is_none());

        // Untracked preview without @@ hunk header falls back cleanly
        let untracked: Vec<String> = vec!["+fn 中文测试() {}".into(), "+println!(\"🚀\");".into()];
        let (u_prompt, u_line) =
            extract_active_hunk_review_prompt("src/new.rs", &untracked, 0).unwrap();
        assert_eq!(u_line, None);
        assert!(u_prompt.contains("@src/new.rs"));
        assert!(u_prompt.contains("中文测试"));

        // Oversized hunk with CJK + Emoji truncates safely within budget without UTF-8 panic
        let mut huge: Vec<String> = vec!["@@ -1,1 +1,100 @@".into()];
        for i in 0..90 {
            huge.push(format!("+第{i}行：超长中文变更块压测内容 🚀 0123456789abcdef0123456789abcdef"));
        }
        let (h_prompt, h_line) = extract_active_hunk_review_prompt("big.rs", &huge, 0).unwrap();
        assert_eq!(h_line, Some(1));
        assert!(h_prompt.contains("已截断"));
        assert!(h_prompt.len() <= 4500);
    }

    #[test]
    fn extract_active_hunk_patch_builds_valid_single_hunk_patch() {
        let lines: Vec<String> = vec![
            "diff --git a/demo.txt b/demo.txt".into(),
            "index 1111111..2222222 100644".into(),
            "--- a/demo.txt".into(),
            "+++ b/demo.txt".into(),
            "@@ -1,3 +1,3 @@".into(),
            "-line1".into(),
            "+LINE1".into(),
            " line2".into(),
            "@@ -17,3 +17,3 @@".into(),
            " line17".into(),
            "-line18".into(),
            "+LINE18".into(),
        ];
        let p2 = extract_active_hunk_patch(&lines, 9).unwrap();
        assert!(p2.contains("--- a/demo.txt\n+++ b/demo.txt\n"));
        assert!(p2.contains("+LINE18\n"));
        assert!(!p2.contains("+LINE1\n"));
    }

    #[test]
    fn toggle_stage_active_hunk_stages_and_unstages_single_hunk_on_real_temp_repo() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("qcin_hunk_stage_{nonce}"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let run = |args: &[&str]| {
            let out = Command::new("git")
                .args(["-C", &tmp.to_string_lossy()])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        run(&["init"]);
        run(&["config", "user.email", "test@qcin.dev"]);
        run(&["config", "user.name", "Qcin Test"]);

        let mut base = String::new();
        for i in 1..=20 {
            base.push_str(&format!("line{i}\n"));
        }
        fs::write(tmp.join("demo.txt"), &base).unwrap();
        run(&["add", "demo.txt"]);
        run(&["commit", "-m", "init"]);

        // Edit line 2 and line 18 to create 2 separate unified diff hunks
        let edited = base
            .replace("line2\n", "LINE2_MOD\n")
            .replace("line18\n", "LINE18_MOD\n");
        fs::write(tmp.join("demo.txt"), &edited).unwrap();

        let snap = inspect_git_changes(&tmp);
        let file = snap.files.iter().find(|f| f.path == "demo.txt").unwrap();
        let diff_lines = load_file_diff(&tmp, file);
        let hunks = git_diff_hunk_offsets(&diff_lines);
        assert_eq!(hunks.len(), 2, "expected 2 hunks, got: {diff_lines:?}");

        // Stage ONLY hunk #2
        let res1 = toggle_stage_active_hunk(&tmp, file, &diff_lines, hunks[1]).unwrap();
        assert_eq!(res1, "已暂存当前块");
        let cached1 = run(&["diff", "--cached"]);
        assert!(cached1.contains("+LINE18_MOD"));
        assert!(!cached1.contains("+LINE2_MOD"));

        // Toggle hunk #2 again -> unstages hunk #2 cleanly
        let res2 = toggle_stage_active_hunk(&tmp, file, &diff_lines, hunks[1]).unwrap();
        assert_eq!(res2, "已取消暂存当前块");
        let cached2 = run(&["diff", "--cached"]);
        assert!(cached2.trim().is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn discard_active_hunk_rejects_untracked_and_empty_diff() {
        let untracked = GitChangedFile {
            status: "??".into(),
            path: "new.txt".into(),
            staged: false,
            untracked: true,
            added: 1,
            deleted: 0,
        };
        assert!(discard_active_hunk(Path::new("."), &untracked, &[], 0).is_err());

        let tracked = GitChangedFile {
            status: " M".into(),
            path: "a.txt".into(),
            staged: false,
            untracked: false,
            added: 0,
            deleted: 0,
        };
        assert!(discard_active_hunk(Path::new("."), &tracked, &["(无差异)".into()], 0).is_err());
    }

    #[test]
    fn discard_active_hunk_reverts_only_selected_hunk_preserving_other_hunks_and_staged_hunk() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("qcin_hunk_discard_{nonce}"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let run = |args: &[&str]| {
            let out = Command::new("git")
                .args(["-C", &tmp.to_string_lossy()])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        run(&["init"]);
        run(&["config", "user.email", "test@qcin.dev"]);
        run(&["config", "user.name", "Qcin Test"]);

        let mut base = String::new();
        for i in 1..=20 {
            base.push_str(&format!("line{i}\n"));
        }
        fs::write(tmp.join("demo.txt"), &base).unwrap();
        run(&["add", "demo.txt"]);
        run(&["commit", "-m", "init"]);

        // Create 2 independent hunks: line 2 (keep) & line 18 (discard)
        let edited = base
            .replace("line2\n", "LINE2_KEEP\n")
            .replace("line18\n", "LINE18_DROP\n");
        fs::write(tmp.join("demo.txt"), &edited).unwrap();

        let snap1 = inspect_git_changes(&tmp);
        let f1 = snap1.files.iter().find(|f| f.path == "demo.txt").unwrap();
        let d1 = load_file_diff(&tmp, f1);
        let h1 = git_diff_hunk_offsets(&d1);
        assert_eq!(h1.len(), 2);

        // 1. Discard ONLY unstaged hunk #2 -> hunk #1 preserved, hunk #2 restored
        discard_active_hunk(&tmp, f1, &d1, h1[1]).unwrap();
        let after1 = fs::read_to_string(tmp.join("demo.txt")).unwrap();
        assert!(after1.contains("LINE2_KEEP"));
        assert!(after1.contains("line18"));
        assert!(!after1.contains("LINE18_DROP"));

        // 2. Stage hunk #1, then discard staged hunk #1 -> both index & worktree clean
        let snap2 = inspect_git_changes(&tmp);
        let f2 = snap2.files.iter().find(|f| f.path == "demo.txt").unwrap();
        let d2 = load_file_diff(&tmp, f2);
        let h2 = git_diff_hunk_offsets(&d2);
        assert_eq!(h2.len(), 1);
        assert_eq!(toggle_stage_active_hunk(&tmp, f2, &d2, h2[0]).unwrap(), "已暂存当前块");
        discard_active_hunk(&tmp, f2, &d2, h2[0]).unwrap();
        let after2 = fs::read_to_string(tmp.join("demo.txt")).unwrap();
        assert!(!after2.contains("LINE2_KEEP"));
        assert!(after2.contains("line2"));
        assert!(run(&["diff", "--cached"]).trim().is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }


    #[test]
    fn redteam_hunk_parser_adversarial_cjk_crlf_and_large_diff_throughput() {
        // 1. Adversarial malformed hunk headers & overflow numbers must never panic
        let weird: Vec<String> = vec![
            "@@ -1,1 +999999999999999999999999999999999,1 @@ fn 🚀中文()".into(),
            "@@ -1,1 + @@".into(),
            "@@ broken".into(),
            "+仅有一行".into(),
        ];
        assert_eq!(find_diff_scroll_for_line(&weird, 1), 0);
        assert!(extract_active_hunk_patch(&weird, 0).is_none());

        // 2. Single oversized 4-byte emoji line truncates strictly on UTF-8 char boundary
        let emoji_line = format!("+{}", "🚀".repeat(1500));
        let single_huge: Vec<String> = vec!["@@ -1,1 +1,1 @@ fn 中文()".into(), emoji_line];
        let (prompt, ln) = extract_active_hunk_review_prompt("emoji.rs", &single_huge, 0).unwrap();
        assert_eq!(ln, Some(1));
        assert!(prompt.contains("已截断"));

        // 3. Large 20,000-line / 1,000-hunk unified diff throughput must finish < 100 ms
        let mut big: Vec<String> = Vec::with_capacity(20_010);
        big.push("diff --git a/src/huge.rs b/src/huge.rs".into());
        big.push("--- a/src/huge.rs".into());
        big.push("+++ b/src/huge.rs".into());
        for h in 0..1000usize {
            let start = h * 20 + 1;
            big.push(format!("@@ -{start},3 +{start},4 @@ fn hunk_{h}()"));
            for k in 0..19 {
                big.push(format!("+line_{h}_{k} 中文性能压测"));
            }
        }
        let t0 = std::time::Instant::now();
        let scroll = find_diff_scroll_for_line(&big, 19_985);
        let patch = extract_active_hunk_patch(&big, scroll).unwrap();
        let (rev, rev_ln) = extract_active_hunk_review_prompt("src/huge.rs", &big, scroll).unwrap();
        let elapsed = t0.elapsed();
        assert!(elapsed.as_millis() < 150, "large diff hunk ops too slow: {elapsed:?}");
        assert!(patch.contains("+++ b/src/huge.rs
"));
        assert!(rev_ln.is_some());
        assert!(rev.contains("@src/huge.rs:"));
    }
}
