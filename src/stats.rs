use crate::history::ChatSummary;
use crate::util::{day_key, last_days, local_today_key};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct DayStat {
    /// Local day key (`YYYY-MM-DD`), used to order the credits trend.
    pub key: String,
    pub label: String,
    pub sessions: u32,
    pub messages: u32,
    pub tool_calls: u32,
    pub tokens: u64,
    /// Credits spent on this day (estimate).
    pub credits: f64,
}

#[derive(Clone, Debug, Default)]
pub struct StatsSummary {
    pub chats: u32,
    pub prompt_tokens: u64,
    pub tool_calls: u32,
    pub messages: u32,
    pub steps: u32,
    pub avg_steps: f32,
    pub avg_duration_ms: u64,
    pub credits: f64,
    pub projects: u32,
    pub active_days: u32,
    pub days: Vec<DayStat>,
    pub tools: Vec<(String, u32)>,
    /// (project, chats, tokens, includes desktop chats)
    pub projects_rank: Vec<(String, u32, u64, bool)>,
    pub accounts: Vec<(usize, u32, u64)>,
    pub context_curve: Vec<u64>,
    pub context_curve_title: String,
    pub context_curve_account: usize,
    pub today_tokens: u64,
    pub today_tools: u32,
    pub today_sessions: u32,
    pub today_messages: u32,
    pub peak_day_tokens: u64,
}

pub fn compute_stats(chats: &[ChatSummary], n_days: usize) -> StatsSummary {
    let mut s = StatsSummary::default();
    let days = last_days(n_days);
    let mut day_map: BTreeMap<String, usize> = BTreeMap::new();
    for (i, (k, _, _)) in days.iter().enumerate() {
        day_map.insert(k.clone(), i);
    }
    s.days = days
        .iter()
        .map(|(key, label, _)| DayStat {
            key: key.clone(),
            label: label.clone(),
            ..Default::default()
        })
        .collect();

    let today = local_today_key();
    let mut tool_map: BTreeMap<String, u32> = BTreeMap::new();
    let mut proj_map: BTreeMap<String, (u32, u64, bool)> = BTreeMap::new();
    let mut acc_map: BTreeMap<usize, (u32, u64)> = BTreeMap::new();
    let mut distinct_days: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

    for c in chats {
        s.chats += 1;
        s.prompt_tokens += c.prompt_tokens;
        s.tool_calls += c.tool_calls;
        s.messages += c.messages;
        s.steps += c.steps.len() as u32;
        s.credits += c.credits;
        let key = day_key(if c.created_at > 0 {
            c.created_at
        } else {
            c.updated_at
        });
        distinct_days.insert(key.clone());
        if let Some(&idx) = day_map.get(&key) {
            let d = &mut s.days[idx];
            d.sessions += 1;
            d.messages += c.messages;
            d.tool_calls += c.tool_calls;
            d.tokens += c.prompt_tokens;
            d.credits += c.credits;
        }
        if key == today {
            s.today_tokens += c.prompt_tokens;
            s.today_tools += c.tool_calls;
            s.today_sessions += 1;
            s.today_messages += c.messages;
        }
        for (t, n) in &c.tools {
            *tool_map.entry(t.clone()).or_insert(0) += *n;
        }
        let proj = if c.project_root.is_empty() {
            c.project.clone()
        } else {
            c.project_root.clone()
        };
        let entry = proj_map.entry(proj).or_insert((0, 0, false));
        entry.0 += 1;
        entry.1 += c.prompt_tokens;
        entry.2 |= c.is_desktop();
        let entry = acc_map.entry(c.slot).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += c.prompt_tokens;
    }
    s.projects = proj_map.len() as u32;
    s.active_days = distinct_days.len() as u32;
    let with_steps: Vec<&ChatSummary> = chats.iter().filter(|c| !c.steps.is_empty()).collect();
    s.avg_steps = if with_steps.is_empty() {
        0.0
    } else {
        s.steps as f32 / with_steps.len() as f32
    };
    if !with_steps.is_empty() {
        s.avg_duration_ms =
            with_steps.iter().map(|c| c.duration_ms).sum::<u64>() / with_steps.len() as u64;
    }
    s.peak_day_tokens = s.days.iter().map(|d| d.tokens).max().unwrap_or(0);

    let mut tools: Vec<(String, u32)> = tool_map.into_iter().collect();
    tools.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    s.tools = tools;

    let mut proj: Vec<(String, u32, u64, bool)> = proj_map
        .into_iter()
        .map(|(k, (n, t, desk))| (shorten_path(&k), n, t, desk))
        .collect();
    proj.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
    s.projects_rank = proj;

    let mut acc: Vec<(usize, u32, u64)> = acc_map
        .into_iter()
        .map(|(slot, (n, t))| (slot, n, t))
        .collect();
    acc.sort_by_key(|a| a.0);
    s.accounts = acc;

    // Context curve: prefer the most recent chat with at least two steps, so the
    // curve is meaningful even when the newest chat is a one-step question.
    let curve_chat = chats
        .iter()
        .filter(|c| c.context_series.len() >= 2)
        .max_by_key(|c| c.updated_at)
        .or_else(|| {
            chats
                .iter()
                .filter(|c| !c.context_series.is_empty())
                .max_by_key(|c| c.updated_at)
        });
    if let Some(c) = curve_chat {
        s.context_curve = c.context_series.clone();
        s.context_curve_title = c.title.clone();
        s.context_curve_account = c.slot;
    }
    s
}

pub fn shorten_path(p: &str) -> String {
    let home = crate::config::home_dir();
    let hs = home.to_string_lossy().to_string();
    if let Some(rest) = p.strip_prefix(&hs) {
        if rest.is_empty() {
            return "~".into();
        }
        return format!("~{}", rest);
    }
    p.to_string()
}

/// Count messages for the local day `today`: answered rows whose `at` is today,
/// dropped rows whose `at` is today, and all pending rows as waiting.
/// Returns `(answered, waiting, dropped)`.
pub fn digest_message_counts(
    answered_at: &[i64],
    dropped_at: &[i64],
    waiting: usize,
    today: &str,
) -> (u32, u32, u32) {
    let answered = answered_at.iter().filter(|t| day_key(**t) == today).count() as u32;
    let dropped = dropped_at.iter().filter(|t| day_key(**t) == today).count() as u32;
    (answered, waiting as u32, dropped)
}

/// Digest input for the local day: sessions, tokens, and tools from today's
/// chats, with the top project and busiest account from the same chats. The
/// session, token, and tool totals match the `today_*` KPI fields.
pub fn today_digest_input(
    chats: &[ChatSummary],
    account_name: impl Fn(usize) -> String,
    answered: u32,
    waiting: u32,
    dropped: u32,
) -> crate::digest::DigestInput {
    let today = local_today_key();
    let mut sessions = 0u32;
    let mut prompt_tokens = 0u64;
    let mut tool_calls = 0u32;
    let mut projects: BTreeMap<String, u32> = BTreeMap::new();
    let mut accounts: BTreeMap<String, u32> = BTreeMap::new();
    for c in chats {
        let key = day_key(if c.created_at > 0 {
            c.created_at
        } else {
            c.updated_at
        });
        if key != today {
            continue;
        }
        sessions += 1;
        prompt_tokens += c.prompt_tokens;
        tool_calls += c.tool_calls;
        let proj = if c.project_root.is_empty() {
            c.project.clone()
        } else {
            c.project_root.clone()
        };
        *projects.entry(shorten_path(&proj)).or_insert(0) += 1;
        *accounts.entry(account_name(c.slot)).or_insert(0) += 1;
    }
    crate::digest::DigestInput {
        sessions,
        prompt_tokens,
        tool_calls,
        projects: projects.into_iter().collect(),
        accounts: accounts.into_iter().collect(),
        answered,
        waiting,
        dropped,
    }
}

/// Today's prompt tokens per account slot (0..MAX_PROFILES), for budget bars.
pub fn today_tokens_by_slot(chats: &[ChatSummary]) -> Vec<u64> {
    let today = local_today_key();
    let mut out = vec![0u64; crate::config::MAX_PROFILES];
    for c in chats {
        let key = day_key(if c.created_at > 0 {
            c.created_at
        } else {
            c.updated_at
        });
        if key == today && c.slot < out.len() {
            out[c.slot] += c.prompt_tokens;
        }
    }
    out
}

/// Credits spent in the local month `month` (`YYYY-MM`), for the monthly budget.
pub fn month_credits(chats: &[ChatSummary], month: &str) -> f64 {
    chats
        .iter()
        .filter(|c| {
            let key = day_key(if c.created_at > 0 {
                c.created_at
            } else {
                c.updated_at
            });
            key.starts_with(month)
        })
        .map(|c| c.credits)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::now_ms;

    fn chat(slot: usize, at_ms: i64, tokens: u64, credits: f64) -> ChatSummary {
        ChatSummary {
            slot,
            project: "proj".into(),
            project_root: "/work/proj".into(),
            created_at: at_ms,
            updated_at: at_ms,
            prompt_tokens: tokens,
            credits,
            tool_calls: 2,
            ..Default::default()
        }
    }

    #[test]
    fn digest_message_counts_use_the_local_day() {
        let now = now_ms();
        let today = local_today_key();
        let yesterday = now - 26 * 60 * 60 * 1000;
        let (a, w, d) =
            digest_message_counts(&[now, now - 1000, yesterday], &[now, yesterday], 2, &today);
        assert_eq!((a, w, d), (2, 2, 1));
        let (a, w, d) = digest_message_counts(&[], &[], 0, &today);
        assert_eq!((a, w, d), (0, 0, 0));
    }

    #[test]
    fn today_digest_input_matches_today_stats() {
        let now = now_ms();
        let old = now - 40 * 24 * 60 * 60 * 1000;
        let chats = vec![
            chat(0, now, 100, 0.5),
            chat(0, now, 50, 0.25),
            chat(1, now, 30, 0.1),
            chat(1, old, 999, 9.0),
        ];
        let s = compute_stats(&chats, 14);
        let input = today_digest_input(&chats, |slot| format!("acct{}", slot + 1), 3, 1, 2);
        assert_eq!(input.sessions, s.today_sessions);
        assert_eq!(input.prompt_tokens, s.today_tokens);
        assert_eq!(input.tool_calls, s.today_tools);
        assert_eq!(input.answered, 3);
        assert_eq!(input.waiting, 1);
        assert_eq!(input.dropped, 2);
        let d = crate::digest::compute(&input);
        assert_eq!(d.busiest_account, "acct1");
        assert_eq!(d.top_project, shorten_path("/work/proj"));
        assert!(crate::digest::markdown(&d).contains("Messages: 3 answered, 1 waiting, 2 dropped"));
    }

    #[test]
    fn day_credits_and_today_tokens_are_bucketed() {
        let now = now_ms();
        let old = now - 40 * 24 * 60 * 60 * 1000;
        let chats = vec![
            chat(0, now, 100, 0.5),
            chat(1, now, 40, 0.25),
            chat(0, old, 7, 1.0),
        ];
        let s = compute_stats(&chats, 7);
        let today = s.days.last().expect("today row");
        assert_eq!(today.tokens, 140);
        assert!(
            (today.credits - 0.75).abs() < 1e-9,
            "credits {}",
            today.credits
        );
        let by_slot = today_tokens_by_slot(&chats);
        assert_eq!(by_slot[0], 100);
        assert_eq!(by_slot[1], 40);
        let month = local_today_key()[..7].to_string();
        let mc = month_credits(&chats, &month);
        assert!((mc - 0.75).abs() < 1e-9, "month credits {}", mc);
        let trend = crate::digest::credits_trend(
            &s.days
                .iter()
                .map(|d| (d.key.clone(), d.credits))
                .collect::<Vec<_>>(),
        );
        assert_eq!(trend.len(), s.days.len());
        assert_eq!(trend.last().map(|(_, v)| *v), Some(0.75));
    }
}
