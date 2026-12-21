//! Remote bus handlers: `/bus` append and `/bus-pull` catch-up for signed peers.

use super::super::*;
use crate::util::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};

impl Control {
    /// `POST /bus` on this PC's fleet server: one bus event from a paired PC.
    /// It is appended to the local bus; it never starts a chat or types a prompt.
    pub fn handle_remote_bus(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct BusIn {
            #[serde(default)]
            id: String,
            #[serde(default)]
            topic: String,
            #[serde(default)]
            from: String,
            #[serde(default)]
            text: String,
            #[serde(default)]
            at: i64,
        }
        let Ok(m) = serde_json::from_str::<BusIn>(body) else {
            return err_json("bad bus JSON");
        };
        let from_tail: String = if m.from.trim().is_empty() {
            "agent".into()
        } else {
            m.from.trim().chars().take(64).collect()
        };
        let from = format!("{}/{}", peer.trim(), from_tail);
        // Remote timestamps are only accepted near this PC's clock so a far-future
        // `at` cannot bypass the per-sender rate limit or the saved-event cap.
        let now = now_ms();
        let at = if m.at > 0 {
            m.at.clamp(now - 5 * 60_000, now + 60_000)
        } else {
            now
        };
        let topic = m.topic.trim().to_string();
        // Structured task-board JSON is sanitized and redacted field-by-field.
        // Plain-text redaction over the JSON envelope can corrupt quotes/braces.
        let text = if topic == crate::autonomy::TASK_BOARD_TOPIC {
            match crate::autonomy::sanitize_task_board_text(&m.text, now) {
                Ok(t) => t,
                Err(e) => return err_json(&e),
            }
        } else {
            redact_secrets(&m.text)
        };
        let side_effect_topic = topic == "coordinator"
            || topic == "claims"
            || topic == crate::autonomy::TASK_BOARD_TOPIC;
        match crate::bus::append(&m.id, &topic, &from, &text, at) {
            Ok(ev) => {
                if side_effect_topic {
                    self.on_pulled_event(peer, &ev.id, &ev.topic, &ev.text, now);
                }
                json!({"ok": true, "seq": ev.seq, "id": ev.id})
            }
            Err(e) if e.contains("duplicate") => {
                // Re-run side effects: an event first stored while trust was
                // `messages` is applied after the human upgrades the peer, and
                // duplicate task/claim events stay idempotent.
                if side_effect_topic {
                    self.on_pulled_event(peer, m.id.trim(), &topic, &text, now);
                }
                json!({"ok": true, "duplicate": true})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /bus-pull` on the fleet server: events after `since` so a peer
    /// that was offline can catch up. Caller is a signed paired peer.
    pub fn handle_remote_bus_pull(&self, _peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct PullIn {
            #[serde(default)]
            since: u64,
        }
        let since = serde_json::from_str::<PullIn>(body)
            .map(|p| p.since)
            .unwrap_or(0);
        let events = crate::bus::read(None, since, 0);
        json!({
            "ok": true,
            "events": events,
            "head": crate::bus::head_seq(),
        })
    }
}
