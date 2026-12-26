use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub fn format_duration_short(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        let m = secs / 60;
        let s = secs % 60;
        format!("{m}m{s:02}s")
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        format!("{h}h{m:02}m")
    }
}

pub struct NotificationGate {
    last_sent: HashMap<String, Instant>,
    cooldown: Duration,
}

impl NotificationGate {
    pub fn new(cooldown_secs: u64) -> Self {
        Self {
            last_sent: HashMap::new(),
            cooldown: Duration::from_secs(cooldown_secs),
        }
    }

    pub fn should_notify(&mut self, key: &str, now: Instant) -> bool {
        if let Some(&prev) = self.last_sent.get(key) {
            if now.saturating_duration_since(prev) < self.cooldown {
                return false;
            }
        }
        self.last_sent.insert(key.to_string(), now);
        true
    }
}

pub fn send_desktop_notification(title: &str, body: &str, urgent: bool) {
    let title = title.to_string();
    let body = body.to_string();
    thread::spawn(move || {
        #[cfg(target_os = "linux")]
        {
            if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none()
            {
                return;
            }
            let urgency = if urgent { "critical" } else { "normal" };
            let _ = Command::new("notify-send")
                .args(["-a", "Qcin", "-u", urgency, "-t", "5000", "--", &title, &body])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = urgent;
            let script = "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run";
            let _ = Command::new("osascript")
                .args(["-e", script, "--", &title, &body])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(windows)]
        {
            let _ = urgent;
            let t_esc = title.replace('\'', "''");
            let b_esc = body.replace('\'', "''");
            let ps = format!(
                "Add-Type -AssemblyName System.Windows.Forms; \
                 Add-Type -AssemblyName System.Drawing; \
                 $n = New-Object System.Windows.Forms.NotifyIcon; \
                 $n.Icon = [System.Drawing.SystemIcons]::Information; \
                 $n.Visible = $true; \
                 $n.ShowBalloonTip(4000, '{t_esc}', '{b_esc}', [System.Windows.Forms.ToolTipIcon]::Info); \
                 Start-Sleep -Milliseconds 4500; \
                 $n.Dispose()"
            );
            let _ = Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        {
            let _ = (title, body, urgent);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_duration_short_covers_seconds_minutes_hours() {
        assert_eq!(format_duration_short(0), "0s");
        assert_eq!(format_duration_short(9), "9s");
        assert_eq!(format_duration_short(59), "59s");
        assert_eq!(format_duration_short(60), "1m00s");
        assert_eq!(format_duration_short(78), "1m18s");
        assert_eq!(format_duration_short(3599), "59m59s");
        assert_eq!(format_duration_short(3600), "1h00m");
        assert_eq!(format_duration_short(5405), "1h30m");
    }

    #[test]
    fn notification_gate_enforces_per_key_cooldown() {
        let mut gate = NotificationGate::new(4);
        let t0 = Instant::now();
        assert!(gate.should_notify("s1", t0));
        assert!(!gate.should_notify("s1", t0 + Duration::from_secs(2)));
        assert!(gate.should_notify("s2", t0 + Duration::from_secs(2)));
        assert!(gate.should_notify("s1", t0 + Duration::from_secs(5)));
    }
}
