use crate::session::{SessionItem, SessionStatus};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

pub const SWARM_FILTER_LABELS: [&str; 4] = ["全部", "运行中", "待确认", "外部发现"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwarmTarget {
    /// Already managed inside Qcin (`sessions[idx]`).
    Managed(usize),
    /// External live Coding Agent process discovered on the local host.
    External {
        pid: u32,
        harness: String,
        cwd: PathBuf,
    },
}

#[derive(Debug, Clone)]
pub struct ExternalAgentProc {
    pub pid: u32,
    pub harness: String,
    pub cwd: PathBuf,
    pub cmdline: String,
}

#[derive(Debug, Clone)]
pub struct SwarmEntry {
    pub title: String,
    pub harness: String,
    pub status: SessionStatus,
    pub has_unread: bool,
    pub live_snippet: String,
    pub target: SwarmTarget,
}

impl SwarmEntry {
    pub fn is_external(&self) -> bool {
        matches!(self.target, SwarmTarget::External { .. })
    }
}

fn extract_live_snippet(item: &SessionItem) -> String {
    if let Some(ref rt) = item.runtime {
        if let Ok(p) = rt.parser.lock() {
            let contents = p.screen().contents();
            if let Some(line) = contents
                .lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty() && l.chars().count() > 2)
            {
                return line.chars().take(90).collect();
            }
        }
    }
    format!("目录: {}", crate::config::format_short_path(&item.path))
}

fn swarm_sort_rank(e: &SwarmEntry) -> u8 {
    match e.status {
        SessionStatus::Blocked => 0,
        SessionStatus::Working => 1,
        SessionStatus::Idle if e.has_unread => 2,
        SessionStatus::Idle => 3,
        SessionStatus::Exited => 4,
        SessionStatus::Dormant => 5,
    }
}

/// Aggregate all managed Qcin sessions and discovered external local Coding Agent processes
/// into a single prioritized Swarm Control Plane list.
pub fn collect_swarm_entries(
    sessions: &[SessionItem],
    external_procs: &[ExternalAgentProc],
) -> Vec<SwarmEntry> {
    let mut entries = Vec::with_capacity(sessions.len() + external_procs.len());
    let mut active_dirs: HashSet<PathBuf> = HashSet::new();

    for (idx, item) in sessions.iter().enumerate() {
        if item.runtime.is_some() {
            let abs = fs::canonicalize(&item.path).unwrap_or_else(|_| item.path.clone());
            active_dirs.insert(abs);
        }
        entries.push(SwarmEntry {
            title: item.meta.display_title().to_string(),
            harness: item.meta.harness.clone(),
            status: item.cached_status,
            has_unread: item.has_unread,
            live_snippet: extract_live_snippet(item),
            target: SwarmTarget::Managed(idx),
        });
    }

    for proc_info in external_procs {
        let abs = fs::canonicalize(&proc_info.cwd).unwrap_or_else(|_| proc_info.cwd.clone());
        if active_dirs.contains(&abs) {
            continue;
        }
        let dir_name = abs
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("external")
            .to_string();
        entries.push(SwarmEntry {
            title: format!("PID {} · {}", proc_info.pid, dir_name),
            harness: proc_info.harness.clone(),
            status: SessionStatus::Working,
            has_unread: false,
            live_snippet: proc_info.cmdline.chars().take(90).collect(),
            target: SwarmTarget::External {
                pid: proc_info.pid,
                harness: proc_info.harness.clone(),
                cwd: proc_info.cwd.clone(),
            },
        });
    }

    entries.sort_by_key(|e| (swarm_sort_rank(e), e.is_external()));
    entries
}

/// Filter Swarm entries by tab: `0 = 全部`, `1 = 运行中`, `2 = 待确认`, `3 = 外部发现`.
pub fn filter_swarm_entries(entries: &[SwarmEntry], filter: usize) -> Vec<&SwarmEntry> {
    entries
        .iter()
        .filter(|e| match filter {
            1 => matches!(e.status, SessionStatus::Working | SessionStatus::Idle),
            2 => e.status == SessionStatus::Blocked || e.has_unread,
            3 => e.is_external(),
            _ => true,
        })
        .collect()
}

fn detect_harness_from_cmdline(parts: &[&str]) -> Option<&'static str> {
    let bin = parts
        .first()
        .and_then(|s| s.rsplit(['/', '\\']).next())
        .unwrap_or("")
        .to_ascii_lowercase();
    let joined = parts.join(" ").to_ascii_lowercase();
    if bin == "pi" || bin == "pi-pure" || joined.contains("/pi-pure") {
        Some("pi")
    } else if bin == "codex" || joined.contains("/@openai/codex") {
        Some("codex")
    } else if bin == "claude" || joined.contains("/@anthropic-ai/claude-code") {
        Some("claude")
    } else if bin == "opencode" {
        Some("opencode")
    } else {
        None
    }
}

/// Pure-Rust local live Coding Agent process scanner (zero subprocesses on Linux via `/proc`).
#[cfg(target_os = "linux")]
pub fn discover_external_agent_procs() -> Vec<ExternalAgentProc> {
    let my_pid = std::process::id();
    let mut results = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return results;
    };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let proc_dir = entry.path();
        // Skip direct child processes spawned by this Qcin instance
        if let Ok(stat) = fs::read_to_string(proc_dir.join("stat")) {
            if let Some(after_comm) = stat.rsplit_once(')').map(|(_, r)| r) {
                let mut fields = after_comm.split_whitespace();
                let _state = fields.next();
                if let Some(ppid_s) = fields.next() {
                    if ppid_s.parse::<u32>().ok() == Some(my_pid) {
                        continue;
                    }
                }
            }
        }
        let Ok(raw_cmd) = fs::read(proc_dir.join("cmdline")) else {
            continue;
        };
        if raw_cmd.is_empty() {
            continue;
        }
        let parts_owned: Vec<String> = raw_cmd
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).to_string())
            .collect();
        let parts_ref: Vec<&str> = parts_owned.iter().map(String::as_str).collect();
        let Some(harness) = detect_harness_from_cmdline(&parts_ref) else {
            continue;
        };
        let Ok(cwd) = fs::read_link(proc_dir.join("cwd")) else {
            continue;
        };
        results.push(ExternalAgentProc {
            pid,
            harness: harness.to_string(),
            cwd,
            cmdline: parts_owned.join(" "),
        });
    }
    results.sort_by_key(|p| p.pid);
    results.truncate(32);
    results
}

#[cfg(not(target_os = "linux"))]
pub fn discover_external_agent_procs() -> Vec<ExternalAgentProc> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionMeta;

    fn mk_session(name: &str, harness: &str, status: SessionStatus, unread: bool) -> SessionItem {
        SessionItem {
            meta: SessionMeta {
                name: name.to_string(),
                title: name.to_string(),
                harness: harness.to_string(),
                created_at: 10,
                last_active_at: 10,
                pinned: false,
                custom_path: None,
                external_session_id: None,
            },
            path: PathBuf::from(format!("/tmp/{name}")),
            runtime: None,
            cached_status: status,
            has_unread: unread,
        }
    }

    #[test]
    fn swarm_prioritizes_blocked_then_working_and_filters_external() {
        let sessions = vec![
            mk_session("dormant-a", "pi", SessionStatus::Dormant, false),
            mk_session("work-b", "codex", SessionStatus::Working, false),
            mk_session("block-c", "claude", SessionStatus::Blocked, true),
        ];
        let ext = vec![ExternalAgentProc {
            pid: 4242,
            harness: "pi".to_string(),
            cwd: PathBuf::from("/tmp/external-proj"),
            cmdline: "pi-pure -c".to_string(),
        }];

        let all = collect_swarm_entries(&sessions, &ext);
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].title, "block-c");
        assert_eq!(all[1].title, "work-b");
        assert_eq!(filter_swarm_entries(&all, 2).len(), 1);
        assert_eq!(filter_swarm_entries(&all, 3).len(), 1);
        assert!(filter_swarm_entries(&all, 3)[0].is_external());
    }

    #[test]
    fn detect_harness_identifies_all_four_agents() {
        assert_eq!(detect_harness_from_cmdline(&["/home/u/.local/bin/pi-pure", "-c"]), Some("pi"));
        assert_eq!(detect_harness_from_cmdline(&["codex", "resume"]), Some("codex"));
        assert_eq!(detect_harness_from_cmdline(&["node", "/usr/lib/@anthropic-ai/claude-code/cli.js"]), Some("claude"));
        assert_eq!(detect_harness_from_cmdline(&["opencode"]), Some("opencode"));
        assert_eq!(detect_harness_from_cmdline(&["bash", "-l"]), None);
    }
}
