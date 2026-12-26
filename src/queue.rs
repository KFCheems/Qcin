use crate::session::SessionStatus;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_QUEUE_LEN_PER_SESSION: usize = 32;
const PERSIST_SCHEMA_VERSION: u32 = 1;
const RESTART_PAUSE_REASON: &str = "重启后已自动暂停（Ctrl+P / 点击恢复）";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedPrompt {
    pub id: u64,
    pub text: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedSessionQueue {
    items: Vec<QueuedPrompt>,
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    pause_reason: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedPromptQueues {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    next_id: u64,
    #[serde(default)]
    queues: HashMap<String, PersistedSessionQueue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueuePollOutcome {
    Idle,
    AutoPaused(String),
    Dispatch(QueuedPrompt),
}

#[derive(Debug, Default)]
struct SessionQueue {
    items: VecDeque<QueuedPrompt>,
    paused: bool,
    pause_reason: Option<String>,
    idle_since: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct PromptQueueManager {
    queues: HashMap<String, SessionQueue>,
    next_id: u64,
}

impl PromptQueueManager {
    pub fn enqueue(&mut self, session_name: &str, text: &str, now_secs: u64) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() || session_name.trim().is_empty() {
            return false;
        }
        let q = self.queues.entry(session_name.to_string()).or_default();
        if q.items.len() >= MAX_QUEUE_LEN_PER_SESSION {
            return false;
        }
        self.next_id = self.next_id.wrapping_add(1).max(1);
        q.items.push_back(QueuedPrompt {
            id: self.next_id,
            text: trimmed.to_string(),
            created_at: now_secs,
        });
        true
    }

    /// Parse multi-line text (including Markdown checklists / bullets / numbered lists) into
    /// individual non-empty prompt lines.
    pub fn parse_batch_lines(raw: &str) -> Vec<String> {
        raw.lines()
            .filter_map(|line| {
                let mut s = line.trim();
                if s.is_empty() {
                    return None;
                }
                // Strip common Markdown bullet / task-list prefixes
                for prefix in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "* [X] ", "- ", "* ", "• "] {
                    if let Some(rest) = s.strip_prefix(prefix) {
                        s = rest.trim();
                        break;
                    }
                }
                // Strip simple numbered list prefix like "1. " or "2) "
                let bytes = s.as_bytes();
                let mut digit_end = 0;
                while digit_end < bytes.len() && bytes[digit_end].is_ascii_digit() {
                    digit_end += 1;
                }
                if digit_end > 0
                    && digit_end <= 3
                    && digit_end + 1 < bytes.len()
                    && (bytes[digit_end] == b'.' || bytes[digit_end] == b')')
                    && bytes[digit_end + 1] == b' '
                {
                    s = s[digit_end + 2..].trim();
                }
                if s.is_empty() {
                    None
                } else {
                    Some(s.to_string())
                }
            })
            .collect()
    }

    /// Batch-enqueue multiple parsed lines in order. Returns `(added, skipped_due_to_cap)`.
    pub fn enqueue_batch_lines(
        &mut self,
        session_name: &str,
        lines: &[String],
        now_secs: u64,
    ) -> (usize, usize) {
        let mut added = 0usize;
        let mut skipped = 0usize;
        for line in lines {
            if self.enqueue(session_name, line, now_secs) {
                added += 1;
            } else if !line.trim().is_empty() {
                skipped += 1;
            }
        }
        (added, skipped)
    }

    pub fn items(&self, session_name: &str) -> Vec<QueuedPrompt> {
        self.queues
            .get(session_name)
            .map(|q| q.items.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn get(&self, session_name: &str, idx: usize) -> Option<QueuedPrompt> {
        self.queues
            .get(session_name)
            .and_then(|q| q.items.get(idx))
            .cloned()
    }

    /// Update a queued prompt's text in-place by its stable ID without changing queue order.
    pub fn update_text_by_id(&mut self, session_name: &str, id: u64, new_text: &str) -> bool {
        let trimmed = new_text.trim();
        if trimmed.is_empty() || session_name.trim().is_empty() {
            return false;
        }
        let Some(q) = self.queues.get_mut(session_name) else {
            return false;
        };
        let Some(item) = q.items.iter_mut().find(|item| item.id == id) else {
            return false;
        };
        item.text = trimmed.to_string();
        true
    }

    pub fn pending_count(&self, session_name: &str) -> usize {
        self.queues
            .get(session_name)
            .map(|q| q.items.len())
            .unwrap_or(0)
    }

    pub fn is_paused(&self, session_name: &str) -> bool {
        self.queues
            .get(session_name)
            .map(|q| q.paused)
            .unwrap_or(false)
    }

    pub fn pause_reason(&self, session_name: &str) -> Option<&str> {
        self.queues
            .get(session_name)
            .and_then(|q| q.pause_reason.as_deref())
    }

    pub fn badge_map(&self) -> HashMap<String, (usize, bool)> {
        self.queues
            .iter()
            .filter_map(|(name, q)| {
                if q.items.is_empty() {
                    None
                } else {
                    Some((name.clone(), (q.items.len(), q.paused)))
                }
            })
            .collect()
    }

    pub fn remove(&mut self, session_name: &str, idx: usize) -> Option<QueuedPrompt> {
        let q = self.queues.get_mut(session_name)?;
        let removed = q.items.remove(idx);
        if q.items.is_empty() {
            q.idle_since = None;
        }
        removed
    }

    pub fn move_up(&mut self, session_name: &str, idx: usize) -> bool {
        let Some(q) = self.queues.get_mut(session_name) else {
            return false;
        };
        if idx == 0 || idx >= q.items.len() {
            return false;
        }
        q.items.swap(idx, idx - 1);
        true
    }

    pub fn move_down(&mut self, session_name: &str, idx: usize) -> bool {
        let Some(q) = self.queues.get_mut(session_name) else {
            return false;
        };
        if idx + 1 >= q.items.len() {
            return false;
        }
        q.items.swap(idx, idx + 1);
        true
    }

    pub fn toggle_pause(&mut self, session_name: &str) -> bool {
        let q = self.queues.entry(session_name.to_string()).or_default();
        q.paused = !q.paused;
        q.idle_since = None;
        if q.paused {
            q.pause_reason = Some("已手动暂停".to_string());
        } else {
            q.pause_reason = None;
        }
        q.paused
    }

    pub fn pop_now(&mut self, session_name: &str) -> Option<QueuedPrompt> {
        let q = self.queues.get_mut(session_name)?;
        q.idle_since = None;
        q.items.pop_front()
    }

    /// Put a popped prompt back at the head of the queue so failed dispatches never scramble FIFO order.
    pub fn requeue_front(&mut self, session_name: &str, mut item: QueuedPrompt) -> bool {
        let trimmed = item.text.trim();
        if trimmed.is_empty() || session_name.trim().is_empty() {
            return false;
        }
        let q = self.queues.entry(session_name.to_string()).or_default();
        if q.items.len() >= MAX_QUEUE_LEN_PER_SESSION {
            return false;
        }
        if item.id == 0 {
            self.next_id = self.next_id.wrapping_add(1).max(1);
            item.id = self.next_id;
        } else {
            self.next_id = self.next_id.max(item.id);
        }
        item.text = trimmed.to_string();
        q.idle_since = None;
        q.items.push_front(item);
        true
    }

    pub fn pause_with_reason(&mut self, session_name: &str, reason: impl Into<String>) {
        let q = self.queues.entry(session_name.to_string()).or_default();
        q.paused = true;
        q.idle_since = None;
        q.pause_reason = Some(reason.into());
    }

    /// Remove queues belonging to deleted or unknown sessions. Returns `true` if any were pruned.
    pub fn prune_unknown_sessions(&mut self, valid_sessions: &HashSet<String>) -> bool {
        let before = self.queues.len();
        self.queues.retain(|slug, q| !q.items.is_empty() && valid_sessions.contains(slug));
        self.queues.len() != before
    }

    /// Load persisted queues from disk. Restored non-empty queues are auto-paused for safety so
    /// Qcin never fires stale prompts into freshly launched or dormant sessions unexpectedly.
    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(persisted) = serde_json::from_str::<PersistedPromptQueues>(&raw) else {
            return Self::default();
        };
        let mut mgr = Self {
            queues: HashMap::new(),
            next_id: persisted.next_id,
        };
        for (session_name, pq) in persisted.queues {
            if session_name.trim().is_empty() {
                continue;
            }
            let mut items = VecDeque::new();
            for mut item in pq.items {
                let trimmed = item.text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if items.len() >= MAX_QUEUE_LEN_PER_SESSION {
                    break;
                }
                item.text = trimmed.to_string();
                if item.id == 0 {
                    mgr.next_id = mgr.next_id.wrapping_add(1).max(1);
                    item.id = mgr.next_id;
                } else {
                    mgr.next_id = mgr.next_id.max(item.id);
                }
                items.push_back(item);
            }
            if items.is_empty() {
                continue;
            }
            let pause_reason = pq
                .pause_reason
                .filter(|s| !s.trim().is_empty())
                .or_else(|| Some(RESTART_PAUSE_REASON.to_string()));
            mgr.queues.insert(
                session_name,
                SessionQueue {
                    items,
                    paused: true,
                    pause_reason,
                    idle_since: None,
                },
            );
        }
        mgr
    }

    /// Atomically persist non-empty queues to disk (or clean up the file if all queues are empty).
    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        let mut persisted_queues = HashMap::new();
        for (session_name, q) in &self.queues {
            if q.items.is_empty() || session_name.trim().is_empty() {
                continue;
            }
            persisted_queues.insert(
                session_name.clone(),
                PersistedSessionQueue {
                    items: q.items.iter().cloned().collect(),
                    paused: q.paused,
                    pause_reason: q.pause_reason.clone(),
                },
            );
        }
        if persisted_queues.is_empty() {
            if path.exists() {
                let _ = fs::remove_file(path);
            }
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create queue state dir: {e}"))?;
        }
        let payload = PersistedPromptQueues {
            version: PERSIST_SCHEMA_VERSION,
            next_id: self.next_id,
            queues: persisted_queues,
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| format!("serialize prompt queues: {e}"))?;
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("prompt_queues.json"),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);
        fs::write(&tmp_path, json).map_err(|e| format!("write temp prompt queues: {e}"))?;
        if let Err(rename_err) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(path);
            if let Err(retry_err) = fs::rename(&tmp_path, path) {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("replace prompt queues: {rename_err}; retry: {retry_err}"));
            }
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn clear(&mut self, session_name: &str) {
        if let Some(q) = self.queues.get_mut(session_name) {
            q.items.clear();
            q.idle_since = None;
            q.pause_reason = None;
        }
    }

    pub fn remove_session(&mut self, session_name: &str) {
        self.queues.remove(session_name);
    }

    pub fn has_any_active_idle_wait(&self) -> bool {
        self.queues
            .values()
            .any(|q| !q.paused && !q.items.is_empty() && q.idle_since.is_some())
    }

    pub fn poll_ready_dispatch(
        &mut self,
        session_name: &str,
        status: SessionStatus,
        now: Instant,
        settle_ms: u64,
    ) -> QueuePollOutcome {
        let Some(q) = self.queues.get_mut(session_name) else {
            return QueuePollOutcome::Idle;
        };
        if q.items.is_empty() {
            q.idle_since = None;
            return QueuePollOutcome::Idle;
        }
        if status == SessionStatus::Blocked {
            q.idle_since = None;
            if !q.paused {
                let reason = "检测到待确认/异常退出，已自动暂停".to_string();
                q.paused = true;
                q.pause_reason = Some(reason.clone());
                return QueuePollOutcome::AutoPaused(reason);
            }
            return QueuePollOutcome::Idle;
        }
        if q.paused {
            q.idle_since = None;
            return QueuePollOutcome::Idle;
        }
        if status == SessionStatus::Idle {
            match q.idle_since {
                None => {
                    q.idle_since = Some(now);
                    QueuePollOutcome::Idle
                }
                Some(since) => {
                    if now.saturating_duration_since(since) >= Duration::from_millis(settle_ms) {
                        q.idle_since = None;
                        if let Some(item) = q.items.pop_front() {
                            return QueuePollOutcome::Dispatch(item);
                        }
                    }
                    QueuePollOutcome::Idle
                }
            }
        } else {
            q.idle_since = None;
            QueuePollOutcome::Idle
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enqueue_trim_cap_and_reorder() {
        let mut mgr = PromptQueueManager::default();
        assert!(!mgr.enqueue("s1", "   \n  ", 1));
        assert!(!mgr.enqueue("", "hello", 1));
        assert!(mgr.enqueue("s1", "  first  ", 1));
        assert!(mgr.enqueue("s1", "second", 2));
        assert!(mgr.enqueue("s1", "third", 3));
        assert_eq!(mgr.pending_count("s1"), 3);
        assert_eq!(mgr.items("s1")[0].text, "first");

        assert!(!mgr.move_up("s1", 0));
        assert!(mgr.move_up("s1", 2));
        assert_eq!(mgr.items("s1")[1].text, "third");
        assert!(mgr.move_down("s1", 0));
        assert_eq!(mgr.items("s1")[1].text, "first");
        assert!(!mgr.move_down("s1", 2));

        let removed = mgr.remove("s1", 1).expect("remove");
        assert_eq!(removed.text, "first");
        assert_eq!(mgr.pending_count("s1"), 2);

        let mut cap_mgr = PromptQueueManager::default();
        for i in 0..MAX_QUEUE_LEN_PER_SESSION {
            assert!(cap_mgr.enqueue("cap", &format!("task-{i}"), i as u64));
        }
        assert!(!cap_mgr.enqueue("cap", "overflow", 99));
        cap_mgr.clear("cap");
        assert_eq!(cap_mgr.pending_count("cap"), 0);
    }

    #[test]
    fn settle_debounce_auto_pause_resume_and_pop_now() {
        let mut mgr = PromptQueueManager::default();
        mgr.enqueue("s1", "step 1", 1);
        mgr.enqueue("s1", "step 2", 2);
        let t0 = Instant::now();

        // First Idle starts settle window
        assert_eq!(
            mgr.poll_ready_dispatch("s1", SessionStatus::Idle, t0, 1200),
            QueuePollOutcome::Idle
        );
        assert!(mgr.has_any_active_idle_wait());
        assert_eq!(
            mgr.poll_ready_dispatch("s1", SessionStatus::Idle, t0 + Duration::from_millis(900), 1200),
            QueuePollOutcome::Idle
        );

        // After settle window expires -> dispatch first item
        match mgr.poll_ready_dispatch("s1", SessionStatus::Idle, t0 + Duration::from_millis(1250), 1200) {
            QueuePollOutcome::Dispatch(item) => assert_eq!(item.text, "step 1"),
            other => panic!("expected dispatch, got {other:?}"),
        }
        assert_eq!(mgr.pending_count("s1"), 1);

        // Blocked auto-pauses once
        match mgr.poll_ready_dispatch("s1", SessionStatus::Blocked, t0 + Duration::from_secs(2), 1200) {
            QueuePollOutcome::AutoPaused(reason) => assert!(reason.contains("暂停")),
            other => panic!("expected auto-pause, got {other:?}"),
        }
        assert!(mgr.is_paused("s1"));
        assert!(mgr.pause_reason("s1").is_some());
        assert_eq!(
            mgr.poll_ready_dispatch("s1", SessionStatus::Blocked, t0 + Duration::from_secs(3), 1200),
            QueuePollOutcome::Idle
        );

        // Resume clears pause reason and dispatches after settle
        assert!(!mgr.toggle_pause("s1"));
        assert!(mgr.pause_reason("s1").is_none());
        assert_eq!(
            mgr.poll_ready_dispatch("s1", SessionStatus::Idle, t0 + Duration::from_secs(4), 1200),
            QueuePollOutcome::Idle
        );
        let badges = mgr.badge_map();
        assert_eq!(badges.get("s1"), Some(&(1, false)));

        let manual = mgr.pop_now("s1").expect("manual pop");
        assert_eq!(manual.text, "step 2");
        assert!(mgr.badge_map().is_empty());
    }

    #[test]
    fn redteam_prompt_queue_cjk_emoji_cap_and_rapid_churn() {
        let mut mgr = PromptQueueManager::default();
        // Whitespace-only / empty inputs must be rejected
        assert!(!mgr.enqueue("s-rt", "", 1));
        assert!(!mgr.enqueue("s-rt", "   \t\n  ", 2));
        assert_eq!(mgr.pending_count("s-rt"), 0);

        // Enforce per-session cap (MAX_QUEUE_LEN_PER_SESSION = 32) with CJK + emoji payloads
        for i in 0..MAX_QUEUE_LEN_PER_SESSION {
            let payload = format!("任务 #{i:02} 🚀 检查边界与中文宽度");
            assert!(mgr.enqueue("s-rt", &payload, 10 + i as u64));
        }
        assert_eq!(mgr.pending_count("s-rt"), MAX_QUEUE_LEN_PER_SESSION);
        assert!(!mgr.enqueue("s-rt", "overflow-item", 999));
        assert_eq!(mgr.pending_count("s-rt"), MAX_QUEUE_LEN_PER_SESSION);

        // Out-of-bounds reorder / removal must never panic
        assert!(!mgr.move_up("s-rt", 0));
        assert!(!mgr.move_up("s-rt", 999));
        assert!(!mgr.move_down("s-rt", MAX_QUEUE_LEN_PER_SESSION - 1));
        assert!(!mgr.move_down("s-rt", 999));
        assert!(mgr.remove("s-rt", 999).is_none());
        assert!(mgr.remove("missing-session", 0).is_none());

        // Valid swap & removal
        assert!(mgr.move_down("s-rt", 0));
        assert!(mgr.move_up("s-rt", 1));
        let removed = mgr.remove("s-rt", 0).expect("remove head");
        assert!(removed.text.starts_with("任务 #00"));
        assert_eq!(mgr.pending_count("s-rt"), MAX_QUEUE_LEN_PER_SESSION - 1);

        // Rapid status churn: Working / Stopped / Idle never premature-dispatches
        let t0 = Instant::now();
        assert_eq!(
            mgr.poll_ready_dispatch("s-rt", SessionStatus::Idle, t0, 1200),
            QueuePollOutcome::Idle
        );
        assert!(mgr.has_any_active_idle_wait());
        assert_eq!(
            mgr.poll_ready_dispatch("s-rt", SessionStatus::Working, t0 + Duration::from_millis(600), 1200),
            QueuePollOutcome::Idle
        );
        assert!(!mgr.has_any_active_idle_wait());
        // Fresh idle settle timer starts anew after Working
        assert_eq!(
            mgr.poll_ready_dispatch("s-rt", SessionStatus::Idle, t0 + Duration::from_millis(1300), 1200),
            QueuePollOutcome::Idle
        );
        match mgr.poll_ready_dispatch("s-rt", SessionStatus::Idle, t0 + Duration::from_millis(2600), 1200) {
            QueuePollOutcome::Dispatch(item) => assert!(item.text.starts_with("任务 #01")),
            other => panic!("expected dispatch after fresh settle, got {other:?}"),
        }

        // Clear and remove_session leave zero leaked state
        mgr.clear("s-rt");
        assert_eq!(mgr.pending_count("s-rt"), 0);
        mgr.remove_session("s-rt");
        assert!(mgr.badge_map().is_empty());
        assert!(!mgr.has_any_active_idle_wait());
    }

    #[test]
    fn persist_roundtrip_auto_pauses_restored_queues_and_cleans_when_empty() {
        let dir = std::env::temp_dir().join(format!(
            "qcin_queue_persist_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("prompt_queues.json");

        let mut mgr = PromptQueueManager::default();
        assert!(mgr.enqueue("sess-a", "第一步：运行 cargo test 🚀", 100));
        assert!(mgr.enqueue("sess-a", "第二步：修复边界问题", 101));
        assert!(mgr.enqueue("sess-b", "keep custom pause", 102));
        mgr.pause_with_reason("sess-b", "等待人工确认");

        mgr.save_to_path(&path).expect("save queues");
        assert!(path.exists());

        let mut restored = PromptQueueManager::load_from_path(&path);
        assert_eq!(restored.pending_count("sess-a"), 2);
        assert!(restored.is_paused("sess-a"));
        assert_eq!(restored.pause_reason("sess-a"), Some(RESTART_PAUSE_REASON));
        assert_eq!(restored.items("sess-a")[0].text, "第一步：运行 cargo test 🚀");

        assert_eq!(restored.pending_count("sess-b"), 1);
        assert!(restored.is_paused("sess-b"));
        assert_eq!(restored.pause_reason("sess-b"), Some("等待人工确认"));

        // New enqueue after restore must produce strictly greater IDs
        let max_old_id = restored
            .items("sess-a")
            .iter()
            .chain(restored.items("sess-b").iter())
            .map(|i| i.id)
            .max()
            .unwrap_or(0);
        assert!(restored.enqueue("sess-a", "第三步", 103));
        assert!(restored.items("sess-a").last().unwrap().id > max_old_id);

        // Emptying all queues removes the state file cleanly
        restored.remove_session("sess-a");
        restored.remove_session("sess-b");
        restored.save_to_path(&path).expect("clean empty queues");
        assert!(!path.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn requeue_front_preserves_fifo_order_and_prune_unknown_sessions_works() {
        let mut mgr = PromptQueueManager::default();
        assert!(mgr.enqueue("s1", "first", 10));
        assert!(mgr.enqueue("s1", "second", 20));
        assert!(mgr.enqueue("orphan", "stale", 30));

        let head = mgr.pop_now("s1").expect("pop first");
        assert_eq!(head.text, "first");
        assert!(mgr.requeue_front("s1", head.clone()));
        let items = mgr.items("s1");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, head.id);
        assert_eq!(items[0].text, "first");
        assert_eq!(items[1].text, "second");

        let mut valid = HashSet::new();
        valid.insert("s1".to_string());
        assert!(mgr.prune_unknown_sessions(&valid));
        assert_eq!(mgr.pending_count("orphan"), 0);
        assert_eq!(mgr.pending_count("s1"), 2);
        assert!(!mgr.prune_unknown_sessions(&valid));

        // Corrupt JSON gracefully falls back to empty manager
        let bad_path = std::env::temp_dir().join(format!(
            "qcin_queue_corrupt_{}.json",
            std::process::id()
        ));
        fs::write(&bad_path, "{not valid json!!!").expect("write bad json");
        let fallback = PromptQueueManager::load_from_path(&bad_path);
        assert!(fallback.badge_map().is_empty());
        let _ = fs::remove_file(&bad_path);
    }

    #[test]
    fn update_text_by_id_edits_in_place_and_rejects_empty_or_missing() {
        let mut mgr = PromptQueueManager::default();
        assert!(mgr.enqueue("s1", "step one", 10));
        assert!(mgr.enqueue("s1", "step two", 20));
        assert!(mgr.enqueue("s1", "step three", 30));

        let mid = mgr.get("s1", 1).expect("mid item");
        assert_eq!(mid.text, "step two");
        assert!(mgr.get("s1", 99).is_none());

        assert!(mgr.update_text_by_id("s1", mid.id, "  第二步：修正命令 🚀  "));
        assert!(!mgr.update_text_by_id("s1", mid.id, "   "));
        assert!(!mgr.update_text_by_id("s1", 999_999, "nope"));
        assert!(!mgr.update_text_by_id("missing", mid.id, "nope"));

        let items = mgr.items("s1");
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].text, "step one");
        assert_eq!(items[1].id, mid.id);
        assert_eq!(items[1].created_at, 20);
        assert_eq!(items[1].text, "第二步：修正命令 🚀");
        assert_eq!(items[2].text, "step three");
    }

    #[test]
    fn enqueue_batch_lines_parses_markdown_checklists_and_respects_cap() {
        let raw = "
            - [ ] 第一步：运行 cargo test
            - [x] 第二步：检查 clippy 警告
            1. 第三步：同步 CHANGELOG.md
            2) 第四步：推送并触发 Release 🚀
            * 第五步：验证热安装
        ";
        let lines = PromptQueueManager::parse_batch_lines(raw);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "第一步：运行 cargo test");
        assert_eq!(lines[1], "第二步：检查 clippy 警告");
        assert_eq!(lines[2], "第三步：同步 CHANGELOG.md");
        assert_eq!(lines[3], "第四步：推送并触发 Release 🚀");
        assert_eq!(lines[4], "第五步：验证热安装");

        let mut mgr = PromptQueueManager::default();
        for i in 0..(MAX_QUEUE_LEN_PER_SESSION - 2) {
            assert!(mgr.enqueue("s-batch", &format!("existing {i}"), 1));
        }
        let (added, skipped) = mgr.enqueue_batch_lines("s-batch", &lines, 2);
        assert_eq!(added, 2);
        assert_eq!(skipped, 3);
        assert_eq!(mgr.pending_count("s-batch"), MAX_QUEUE_LEN_PER_SESSION);
    }
}
