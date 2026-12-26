use crate::session::SessionStatus;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const MAX_QUEUE_LEN_PER_SESSION: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedPrompt {
    pub id: u64,
    pub text: String,
    pub created_at: u64,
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

    pub fn items(&self, session_name: &str) -> Vec<QueuedPrompt> {
        self.queues
            .get(session_name)
            .map(|q| q.items.iter().cloned().collect())
            .unwrap_or_default()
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
}
