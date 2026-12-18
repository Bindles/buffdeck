//! Today digest: a short summary of the day's sessions, tokens, tools, and
//! message results for the Stats screen and the COPY DIGEST button.

/// Raw counts for one local day, collected by the app from chats, stats, and
/// the message log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DigestInput {
    pub sessions: u32,
    pub prompt_tokens: u64,
    pub tool_calls: u32,
    /// (project name, session count)
    pub projects: Vec<(String, u32)>,
    /// (account label, session count)
    pub accounts: Vec<(String, u32)>,
    pub answered: u32,
    pub waiting: u32,
    pub dropped: u32,
}

/// Values shown in the TODAY DIGEST card and in the copied Markdown text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Digest {
    pub sessions: u32,
    pub prompt_tokens: u64,
    pub tool_calls: u32,
    pub top_project: String,
    pub busiest_account: String,
    pub answered: u32,
    pub waiting: u32,
    pub dropped: u32,
}

/// Highest count in `items`; ties go to the name that sorts first. Empty input
/// or only zero counts gives `—`.
pub fn top_of(items: &[(String, u32)]) -> String {
    let mut best: Option<(&str, u32)> = None;
    for (name, count) in items {
        if *count == 0 || name.trim().is_empty() {
            continue;
        }
        match best {
            None => best = Some((name.as_str(), *count)),
            Some((b_name, b_count)) => {
                if *count > b_count || (*count == b_count && name.as_str() < b_name) {
                    best = Some((name.as_str(), *count));
                }
            }
        }
    }
    best.map(|(name, _)| name.to_string())
        .unwrap_or_else(|| "—".to_string())
}

pub fn compute(input: &DigestInput) -> Digest {
    Digest {
        sessions: input.sessions,
        prompt_tokens: input.prompt_tokens,
        tool_calls: input.tool_calls,
        top_project: top_of(&input.projects),
        busiest_account: top_of(&input.accounts),
        answered: input.answered,
        waiting: input.waiting,
        dropped: input.dropped,
    }
}

/// Short plain-text Markdown summary for the clipboard (COPY DIGEST).
pub fn markdown(d: &Digest) -> String {
    format!(
        "## Today\n- Sessions: {}\n- Prompt tokens: {} (estimate)\n- Tool calls: {}\n- Top project: {}\n- Busiest account: {}\n- Messages: {} answered, {} waiting, {} dropped\n",
        d.sessions,
        d.prompt_tokens,
        d.tool_calls,
        d.top_project,
        d.busiest_account,
        d.answered,
        d.waiting,
        d.dropped
    )
}

/// One compact line for a KPI tile or a toast.
#[allow(dead_code)]
pub fn one_line(d: &Digest) -> String {
    format!(
        "Today: {} sessions · {} tokens · {} tools · top {} · busiest {} · {} answered, {} waiting, {} dropped",
        d.sessions,
        fmt_tokens(d.prompt_tokens),
        d.tool_calls,
        d.top_project,
        d.busiest_account,
        d.answered,
        d.waiting,
        d.dropped
    )
}

/// Format a token count with k/M suffixes: `999`, `1.0k`, `12.3k`, `1.5M`.
pub fn fmt_tokens(n: u64) -> String {
    if n < 1_000 {
        format!("{}", n)
    } else if n < 1_000_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    }
}

/// (day label, credits) pairs in day order, with negative and non-finite
/// values dropped (the credits trend line).
pub fn credits_trend(credits_by_day: &[(String, f64)]) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = credits_by_day
        .iter()
        .filter(|(_, v)| v.is_finite() && *v >= 0.0)
        .cloned()
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_of_handles_ties_empty_and_zero() {
        let items = vec![
            ("Work".to_string(), 3),
            ("Alpha".to_string(), 3),
            ("Other".to_string(), 1),
        ];
        assert_eq!(
            top_of(&items),
            "Alpha",
            "ties go to the name that sorts first"
        );
        assert_eq!(top_of(&[]), "—");
        let zeros = vec![("Work".to_string(), 0), ("Home".to_string(), 0)];
        assert_eq!(top_of(&zeros), "—");
        let empty_name = vec![(String::new(), 9), ("Home".to_string(), 2)];
        assert_eq!(top_of(&empty_name), "Home");
    }

    #[test]
    fn compute_picks_top_project_and_busiest_account() {
        let input = DigestInput {
            sessions: 5,
            prompt_tokens: 12_345,
            tool_calls: 42,
            projects: vec![("Work".to_string(), 2), ("Play".to_string(), 3)],
            accounts: vec![("Account 1".to_string(), 1), ("Account 3".to_string(), 4)],
            answered: 4,
            waiting: 1,
            dropped: 2,
        };
        let d = compute(&input);
        assert_eq!(d.sessions, 5);
        assert_eq!(d.prompt_tokens, 12_345);
        assert_eq!(d.tool_calls, 42);
        assert_eq!(d.top_project, "Play");
        assert_eq!(d.busiest_account, "Account 3");
        assert_eq!(d.answered, 4);
        assert_eq!(d.waiting, 1);
        assert_eq!(d.dropped, 2);
    }

    #[test]
    fn markdown_and_one_line_contain_numbers_and_labels() {
        let d = Digest {
            sessions: 3,
            prompt_tokens: 12_345,
            tool_calls: 42,
            top_project: "Work".to_string(),
            busiest_account: "Account 1".to_string(),
            answered: 4,
            waiting: 1,
            dropped: 2,
        };
        let md = markdown(&d);
        for needle in [
            "## Today",
            "Sessions: 3",
            "Prompt tokens: 12345 (estimate)",
            "Tool calls: 42",
            "Top project: Work",
            "Busiest account: Account 1",
            "Messages: 4 answered, 1 waiting, 2 dropped",
        ] {
            assert!(md.contains(needle), "markdown missing {:?}: {}", needle, md);
        }
        let line = one_line(&d);
        for needle in [
            "3 sessions",
            "12.3k tokens",
            "42 tools",
            "top Work",
            "busiest Account 1",
            "4 answered, 1 waiting, 2 dropped",
        ] {
            assert!(
                line.contains(needle),
                "one_line missing {:?}: {}",
                needle,
                line
            );
        }
    }

    #[test]
    fn fmt_tokens_formats_suffixes() {
        assert_eq!(fmt_tokens(0), "0");
        assert_eq!(fmt_tokens(999), "999");
        assert_eq!(fmt_tokens(1_000), "1.0k");
        assert_eq!(fmt_tokens(12_345), "12.3k");
        assert_eq!(fmt_tokens(999_999), "1000.0k");
        assert_eq!(fmt_tokens(1_000_000), "1.0M");
        assert_eq!(fmt_tokens(1_500_000), "1.5M");
    }

    #[test]
    fn credits_trend_sorts_and_filters() {
        let input = vec![
            ("2026-12-15".to_string(), 1.5),
            ("2026-12-13".to_string(), 0.0),
            ("2026-12-14".to_string(), -2.0),
            ("2026-12-16".to_string(), f64::NAN),
            ("2026-12-17".to_string(), 3.25),
        ];
        let out = credits_trend(&input);
        assert_eq!(
            out,
            vec![
                ("2026-12-13".to_string(), 0.0),
                ("2026-12-15".to_string(), 1.5),
                ("2026-12-17".to_string(), 3.25),
            ]
        );
        assert!(credits_trend(&[]).is_empty());
    }
}
