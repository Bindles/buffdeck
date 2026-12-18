//! Outgoing message delivery state with retry, backoff, and hold deadlines.
//!
//! ROADMAP item 6: one delivery state per outgoing message (`queued`, `sent`,
//! `delivered`, `answered`, `dropped`, `expired`) with attempt count, last
//! error, and retry schedule. Saved in `messages.json` by the message log.

use serde::{Deserialize, Serialize};

/// Default hold time for an outgoing message (1 hour).
pub const DEFAULT_HOLD_MS: i64 = 60 * 60 * 1000;

/// Retry backoff delays in milliseconds. The last value repeats after that.
pub const BACKOFF_MS: [i64; 5] = [5_000, 15_000, 45_000, 120_000, 300_000];

/// One delivery state per outgoing message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeliveryState {
    /// Waiting to reach the peer; retried with backoff until the hold deadline.
    #[default]
    Queued,
    /// The peer accepted the request; now waiting for the reply.
    Sent,
    /// The peer confirmed delivery to its queue or tab.
    Delivered,
    /// A reply (auto-reply or reply) arrived.
    Answered,
    /// Dropped for a recorded reason (refused, cancelled, no target, ...).
    Dropped,
    /// The hold deadline passed before an answer arrived.
    Expired,
}

fn default_hold_ms() -> i64 {
    DEFAULT_HOLD_MS
}

/// Delivery bookkeeping for one outgoing message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    #[serde(default)]
    pub state: DeliveryState,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub last_error: String,
    #[serde(default)]
    pub next_attempt_at: i64,
    #[serde(default)]
    pub hold_until: i64,
    #[serde(default = "default_hold_ms")]
    pub hold_ms: i64,
    #[serde(default)]
    pub sent_at: i64,
    #[serde(default)]
    pub delivered_at: i64,
    #[serde(default)]
    pub answered_at: i64,
}

impl Delivery {
    /// A fresh queued message. `hold_ms <= 0` uses [`DEFAULT_HOLD_MS`].
    pub fn queued(now_ms: i64, hold_ms: i64) -> Self {
        let hold_ms = if hold_ms <= 0 {
            DEFAULT_HOLD_MS
        } else {
            hold_ms
        };
        Delivery {
            state: DeliveryState::Queued,
            attempts: 0,
            last_error: String::new(),
            next_attempt_at: now_ms,
            hold_until: now_ms.saturating_add(hold_ms),
            hold_ms,
            sent_at: 0,
            delivered_at: 0,
            answered_at: 0,
        }
    }

    /// Delay before the next retry after `attempts` failed attempts.
    pub fn backoff_delay(attempts: u32) -> i64 {
        let idx = (attempts.saturating_sub(1) as usize).min(BACKOFF_MS.len() - 1);
        BACKOFF_MS[idx]
    }

    /// True when a queued message should be tried now.
    ///
    /// Only `Queued` messages retry. `Sent`, `Delivered`, and terminal states
    /// are never due again (a sent request waits for its reply until the hold
    /// deadline).
    pub fn is_due(&self, now_ms: i64) -> bool {
        self.state == DeliveryState::Queued && now_ms >= self.next_attempt_at
    }

    /// True when the message is still waiting and passed its hold deadline.
    pub fn is_expired(&self, now_ms: i64) -> bool {
        matches!(self.state, DeliveryState::Queued | DeliveryState::Sent)
            && now_ms >= self.hold_until
    }

    /// The peer accepted the request: state becomes `Sent` and the attempt is
    /// counted. The message is no longer retried; it waits for a reply until
    /// the hold deadline.
    pub fn record_sent(&mut self, now_ms: i64) {
        self.state = DeliveryState::Sent;
        self.attempts = self.attempts.saturating_add(1);
        self.sent_at = now_ms;
        self.last_error.clear();
        self.next_attempt_at = now_ms.saturating_add(Self::backoff_delay(self.attempts.max(1)));
    }

    /// One failed attempt: count it, keep the error, and schedule the next try
    /// with backoff. The state stays `Queued`.
    pub fn record_failure(&mut self, now_ms: i64, err: &str) {
        self.attempts = self.attempts.saturating_add(1);
        self.last_error = err.to_string();
        self.next_attempt_at = now_ms.saturating_add(Self::backoff_delay(self.attempts));
    }

    /// The peer confirmed delivery. Kept for an explicit delivery ack; the
    /// current protocol treats an accepted `/msg` as `Sent` until the reply.
    #[allow(dead_code)]
    pub fn record_delivered(&mut self, now_ms: i64) {
        self.state = DeliveryState::Delivered;
        self.delivered_at = now_ms;
        self.last_error.clear();
        self.next_attempt_at = 0;
    }

    /// A reply arrived.
    pub fn record_answered(&mut self, now_ms: i64) {
        self.state = DeliveryState::Answered;
        self.answered_at = now_ms;
        if self.delivered_at == 0 {
            self.delivered_at = now_ms;
        }
        self.last_error.clear();
        self.next_attempt_at = 0;
    }

    /// Drop the message with a recorded reason.
    pub fn drop_with(&mut self, reason: &str) {
        self.state = DeliveryState::Dropped;
        self.last_error = reason.to_string();
        self.next_attempt_at = 0;
    }

    /// Move a waiting message past its hold deadline to `Expired` with the
    /// deadline reason. Returns true when the message expired now.
    pub fn expire(&mut self, now_ms: i64) -> bool {
        if !self.is_expired(now_ms) {
            return false;
        }
        self.state = DeliveryState::Expired;
        self.last_error = Self::expire_reason(self.hold_ms);
        self.next_attempt_at = 0;
        true
    }

    /// The drop reason for a message that outlived its hold time.
    pub fn expire_reason(hold_ms: i64) -> String {
        let hold_ms = if hold_ms <= 0 {
            DEFAULT_HOLD_MS
        } else {
            hold_ms
        };
        let minutes = ((hold_ms.saturating_add(59_999)) / 60_000).max(1);
        format!("no answer within {} minutes", minutes)
    }

    /// Short state line for `buffdeck-msg list` and the FLEET card.
    pub fn next_try_text(&self, now_ms: i64) -> String {
        match self.state {
            DeliveryState::Queued => {
                let next_try = self.attempts.saturating_add(1);
                let delay = self.next_attempt_at.saturating_sub(now_ms).max(0);
                if delay == 0 {
                    format!("QUEUED · try {} · next now", next_try)
                } else if delay >= 60_000 {
                    format!(
                        "QUEUED · try {} · next in {}m",
                        next_try,
                        delay.saturating_add(59_999) / 60_000
                    )
                } else {
                    format!(
                        "QUEUED · try {} · next in {}s",
                        next_try,
                        delay.saturating_add(999) / 1_000
                    )
                }
            }
            DeliveryState::Sent => {
                format!("SENT · try {} · waiting for reply", self.attempts)
            }
            DeliveryState::Delivered => "DELIVERED".to_string(),
            DeliveryState::Answered => "ANSWERED".to_string(),
            DeliveryState::Dropped => "DROPPED".to_string(),
            DeliveryState::Expired => "EXPIRED".to_string(),
        }
    }
}

/// Parse a hold duration: `30s`, `15m`, `1h`, or a plain number of minutes.
/// Returns milliseconds. Zero, negative, and unknown text are errors.
pub fn parse_hold(text: &str) -> Result<i64, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("hold time is empty (use for example 30m, 1h, or minutes)".to_string());
    }
    let (digits, unit_ms): (&str, i64) = match t.as_bytes().last() {
        Some(b's') | Some(b'S') => (&t[..t.len() - 1], 1_000),
        Some(b'm') | Some(b'M') => (&t[..t.len() - 1], 60_000),
        Some(b'h') | Some(b'H') => (&t[..t.len() - 1], 60 * 60_000),
        _ => (t, 60_000),
    };
    let digits = digits.trim();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "invalid hold time '{}' (use for example 30m, 1h, or a number of minutes)",
            text.trim()
        ));
    }
    let value: i64 = digits
        .parse()
        .map_err(|_| format!("hold time '{}' is too large", text.trim()))?;
    if value <= 0 {
        return Err("hold time must be more than zero".to_string());
    }
    value
        .checked_mul(unit_ms)
        .ok_or_else(|| format!("hold time '{}' is too large", text.trim()))
}

/// Find `--hold N` or `--hold=N` in command words. Returns
/// [`DEFAULT_HOLD_MS`] when no hold flag is present.
pub fn hold_from_words(words: &[String]) -> Result<i64, String> {
    let mut i = 0;
    while i < words.len() {
        let w = &words[i];
        if w == "--hold" {
            let Some(v) = words.get(i + 1) else {
                return Err("--hold needs a value (for example 30m or 1h)".to_string());
            };
            return parse_hold(v);
        }
        if let Some(v) = w.strip_prefix("--hold=") {
            return parse_hold(v);
        }
        i += 1;
    }
    Ok(DEFAULT_HOLD_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_schedule_and_clamp() {
        assert_eq!(Delivery::backoff_delay(0), 5_000);
        assert_eq!(Delivery::backoff_delay(1), 5_000);
        assert_eq!(Delivery::backoff_delay(2), 15_000);
        assert_eq!(Delivery::backoff_delay(3), 45_000);
        assert_eq!(Delivery::backoff_delay(4), 120_000);
        assert_eq!(Delivery::backoff_delay(5), 300_000);
        assert_eq!(Delivery::backoff_delay(6), 300_000);
        assert_eq!(Delivery::backoff_delay(99), 300_000);
    }

    #[test]
    fn queued_failure_retry_and_sent() {
        let mut d = Delivery::queued(1_000, 60_000);
        assert_eq!(d.state, DeliveryState::Queued);
        assert_eq!(d.hold_until, 61_000);
        assert!(d.is_due(1_000));
        assert!(!d.is_due(999));

        d.record_failure(1_000, "connection refused");
        assert_eq!(d.attempts, 1);
        assert_eq!(d.last_error, "connection refused");
        assert_eq!(d.next_attempt_at, 6_000);
        assert!(!d.is_due(5_999));
        assert!(d.is_due(6_000));
        assert_eq!(d.state, DeliveryState::Queued);

        d.record_failure(6_000, "timeout");
        assert_eq!(d.attempts, 2);
        assert_eq!(d.next_attempt_at, 21_000);
        assert_eq!(d.last_error, "timeout");

        d.record_sent(21_000);
        assert_eq!(d.state, DeliveryState::Sent);
        assert_eq!(d.attempts, 3);
        assert_eq!(d.sent_at, 21_000);
        assert!(d.last_error.is_empty());
        assert!(!d.is_due(1_000_000), "a sent message is not retried");
        assert!(!d.is_expired(60_999));
        assert!(d.is_expired(61_000));
    }

    #[test]
    fn delivered_and_answered_transitions() {
        let mut d = Delivery::queued(0, 0);
        assert_eq!(d.hold_ms, DEFAULT_HOLD_MS);
        d.record_delivered(100);
        assert_eq!(d.state, DeliveryState::Delivered);
        assert_eq!(d.delivered_at, 100);
        assert!(!d.is_due(10_000_000));
        assert!(!d.is_expired(10_000_000));
        d.record_answered(200);
        assert_eq!(d.state, DeliveryState::Answered);
        assert_eq!(d.answered_at, 200);
        assert_eq!(d.delivered_at, 100);
        assert!(!d.expire(10_000_000));
        assert_eq!(d.state, DeliveryState::Answered);
    }

    #[test]
    fn expire_at_hold_deadline_with_reason() {
        let mut d = Delivery::queued(10_000, 30 * 60_000);
        assert!(!d.expire(10_000 + 30 * 60_000 - 1));
        assert_eq!(d.state, DeliveryState::Queued);
        assert!(d.expire(10_000 + 30 * 60_000));
        assert_eq!(d.state, DeliveryState::Expired);
        assert_eq!(d.last_error, "no answer within 30 minutes");
        assert!(!d.expire(20_000_000));
        assert_eq!(
            Delivery::expire_reason(3_600_000),
            "no answer within 60 minutes"
        );
        assert_eq!(
            Delivery::expire_reason(90_000),
            "no answer within 2 minutes"
        );
        assert_eq!(Delivery::expire_reason(1), "no answer within 1 minutes");
        // A sent message also expires at the hold deadline.
        let mut s = Delivery::queued(0, 60_000);
        s.record_sent(1_000);
        assert!(s.expire(60_000));
        assert_eq!(s.state, DeliveryState::Expired);
        assert_eq!(s.last_error, "no answer within 1 minutes");
    }

    #[test]
    fn drop_with_sets_reason() {
        let mut d = Delivery::queued(0, 0);
        d.drop_with("cancelled by sender");
        assert_eq!(d.state, DeliveryState::Dropped);
        assert_eq!(d.last_error, "cancelled by sender");
        assert!(!d.is_due(10_000_000));
        assert!(!d.expire(10_000_000));
    }

    #[test]
    fn hold_parsing() {
        assert_eq!(parse_hold("30s"), Ok(30_000));
        assert_eq!(parse_hold("15m"), Ok(900_000));
        assert_eq!(parse_hold("2h"), Ok(7_200_000));
        assert_eq!(parse_hold("10"), Ok(600_000));
        assert_eq!(parse_hold(" 45M "), Ok(2_700_000));
        assert!(parse_hold("").is_err());
        assert!(parse_hold("0").is_err());
        assert!(parse_hold("0m").is_err());
        assert!(parse_hold("-5m").is_err());
        assert!(parse_hold("abc").is_err());
        assert!(parse_hold("12x").is_err());
        assert!(parse_hold("99999999999999999999h").is_err());
    }

    #[test]
    fn hold_from_words_finds_flag() {
        let words = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(hold_from_words(&words(&["a3", "hi"])), Ok(DEFAULT_HOLD_MS));
        assert_eq!(
            hold_from_words(&words(&["a3", "hi", "--hold", "20m"])),
            Ok(1_200_000)
        );
        assert_eq!(hold_from_words(&words(&["--hold=2h", "a3"])), Ok(7_200_000));
        assert!(hold_from_words(&words(&["a3", "--hold"])).is_err());
    }

    #[test]
    fn next_try_text_shows_state_and_countdown() {
        let mut d = Delivery::queued(1_000, 60_000);
        assert_eq!(d.next_try_text(1_000), "QUEUED · try 1 · next now");
        d.record_failure(1_000, "refused");
        assert_eq!(d.next_try_text(1_000), "QUEUED · try 2 · next in 5s");
        assert_eq!(d.next_try_text(3_500), "QUEUED · try 2 · next in 3s");
        assert_eq!(d.next_try_text(6_000), "QUEUED · try 2 · next now");
        let mut long = Delivery::queued(0, 0);
        long.next_attempt_at = 125_000;
        assert_eq!(long.next_try_text(0), "QUEUED · try 1 · next in 3m");
        let mut sent = Delivery::queued(0, 0);
        sent.record_sent(1_000);
        assert!(sent.next_try_text(2_000).starts_with("SENT · try 1"));
        let mut done = Delivery::queued(0, 0);
        done.record_answered(10);
        assert_eq!(done.next_try_text(10), "ANSWERED");
        let mut dropped = Delivery::queued(0, 0);
        dropped.drop_with("x");
        assert_eq!(dropped.next_try_text(10), "DROPPED");
    }

    #[test]
    fn serde_roundtrip_and_old_json_defaults() {
        let mut d = Delivery::queued(1_000, 120_000);
        d.record_failure(1_000, "refused");
        let text = serde_json::to_string(&d).unwrap();
        let back: Delivery = serde_json::from_str(&text).unwrap();
        assert_eq!(back, d);

        // Old or hand-written JSON with only a few fields loads with defaults.
        let old: Delivery = serde_json::from_str(r#"{"state":"queued","attempts":1}"#).unwrap();
        assert_eq!(old.state, DeliveryState::Queued);
        assert_eq!(old.attempts, 1);
        assert_eq!(old.hold_ms, DEFAULT_HOLD_MS);
        assert_eq!(old.last_error, "");
        assert_eq!(old.hold_until, 0);
        let empty: Delivery = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.state, DeliveryState::Queued);
        assert_eq!(empty.hold_ms, DEFAULT_HOLD_MS);
        for (s, st) in [
            ("queued", DeliveryState::Queued),
            ("sent", DeliveryState::Sent),
            ("delivered", DeliveryState::Delivered),
            ("answered", DeliveryState::Answered),
            ("dropped", DeliveryState::Dropped),
            ("expired", DeliveryState::Expired),
        ] {
            let parsed: DeliveryState = serde_json::from_str(&format!("\"{}\"", s)).unwrap();
            assert_eq!(parsed, st);
        }
    }
}
