use crate::history::ChatSummary;
use crate::util::{day_key, last_days, local_today_key};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct DayStat {
    pub label: String,
    pub sessions: u32,
    pub messages: u32,
    pub tool_calls: u32,
    pub tokens: u64,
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
        .map(|(_, label, _)| DayStat {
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
        let key = day_key(if c.created_at > 0 { c.created_at } else { c.updated_at });
        distinct_days.insert(key.clone());
        if let Some(&idx) = day_map.get(&key) {
            let d = &mut s.days[idx];
            d.sessions += 1;
            d.messages += c.messages;
            d.tool_calls += c.tool_calls;
            d.tokens += c.prompt_tokens;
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
