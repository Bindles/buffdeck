//! Named teams and broadcast summaries (ROADMAP item 17, pure parts).
//!
//! A team is a named list of up to 12 targets, for example
//! `@reviewers = a3,a4,PC-B/a2`. Anywhere a target is accepted, `@name`
//! expands to the team's targets. `ask @name` fans out one request per target
//! and prints one summary: who answered, who is still pending, and who failed.

use serde::{Deserialize, Serialize};

/// One broadcast allows at most this many targets (after team expansion).
pub const MAX_TEAM_TARGETS: usize = 12;

/// A named group of targets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub name: String,
    pub targets: Vec<String>,
}

/// Trim, strip one leading `@`, and lowercase a team name for lookup.
pub fn normalize_name(name: &str) -> String {
    let trimmed = name.trim();
    let stripped = trimmed.strip_prefix('@').unwrap_or(trimmed);
    stripped.trim().to_lowercase()
}

/// Validate and normalize a team name: non-empty, lowercase letters, digits,
/// `_`, or `-` only. Returns the normalized name (without `@`).
pub fn validate_name(name: &str) -> Result<String, String> {
    let normalized = normalize_name(name);
    if normalized.is_empty() {
        return Err("team name is empty".to_string());
    }
    if normalized
        .chars()
        .any(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'))
    {
        return Err(format!(
            "team name '{}' may only use letters, digits, '_' or '-' (no spaces or commas)",
            name.trim()
        ));
    }
    Ok(normalized)
}

/// Validate targets: trim, drop empties, remove case-insensitive duplicates,
/// require at least one target and at most `MAX_TEAM_TARGETS`.
pub fn validate_targets(targets: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for raw in targets {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if out.iter().any(|seen| seen.eq_ignore_ascii_case(t)) {
            continue;
        }
        out.push(t.to_string());
    }
    if out.is_empty() {
        return Err("a team needs at least one target".to_string());
    }
    if out.len() > MAX_TEAM_TARGETS {
        return Err(format!(
            "a team can have at most {} targets (got {})",
            MAX_TEAM_TARGETS,
            out.len()
        ));
    }
    Ok(out)
}

/// Validate a team's name and targets and return the cleaned team.
pub fn validate_team(name: &str, targets: &[String]) -> Result<Team, String> {
    let name = validate_name(name)?;
    let targets = validate_targets(targets)?;
    Ok(Team { name, targets })
}

/// True when `token` names a team (`@name` with a non-empty name).
pub fn is_team_token(token: &str) -> bool {
    let t = token.trim();
    t.starts_with('@') && t.len() > 1
}

/// Split a target list such as `"a3, a4  PC-B/a2"` into trimmed tokens.
pub fn parse_target_list(spec: &str) -> Vec<String> {
    spec.split(|c: char| c == ',' || c.is_whitespace())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Expand one token. A plain target stays as-is; `@name` expands to the
/// team's targets in team order. Unknown teams return a clear error.
pub fn expand_token(token: &str, teams: &[Team]) -> Result<Vec<String>, String> {
    let t = token.trim();
    if t.is_empty() {
        return Ok(Vec::new());
    }
    if is_team_token(t) {
        let name = normalize_name(t);
        let team = teams
            .iter()
            .find(|team| normalize_name(&team.name) == name)
            .ok_or_else(|| format!("unknown team @{}", name))?;
        return Ok(team.targets.clone());
    }
    Ok(vec![t.to_string()])
}

/// Expand every token (teams and plain targets), de-duplicating targets
/// case-insensitively while preserving order. The first error wins.
pub fn expand_targets(tokens: &[String], teams: &[Team]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for token in tokens {
        for target in expand_token(token, teams)? {
            if !out
                .iter()
                .any(|seen: &String| seen.eq_ignore_ascii_case(&target))
            {
                out.push(target);
            }
        }
    }
    Ok(out)
}

/// Add a validated team. Refuses duplicate names (case-insensitive).
pub fn add_team(teams: &mut Vec<Team>, team: Team) -> Result<(), String> {
    let clean = validate_team(&team.name, &team.targets)?;
    if teams.iter().any(|t| normalize_name(&t.name) == clean.name) {
        return Err(format!("team @{} already exists", clean.name));
    }
    teams.push(clean);
    Ok(())
}

/// Remove a team by name (case-insensitive, optional leading `@`).
pub fn remove_team(teams: &mut Vec<Team>, name: &str) -> bool {
    let wanted = normalize_name(name);
    if let Some(idx) = teams.iter().position(|t| normalize_name(&t.name) == wanted) {
        teams.remove(idx);
        return true;
    }
    false
}

/// Text for `buffdeck-msg team list`: one line per team, or "no teams".
pub fn team_list_text(teams: &[Team]) -> String {
    if teams.is_empty() {
        return "no teams".to_string();
    }
    let mut out = String::new();
    for (i, team) in teams.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push('@');
        out.push_str(&team.name);
        out.push_str(" = ");
        out.push_str(&team.targets.join(","));
    }
    out
}

/// State of one target in a broadcast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BroadcastState {
    Answered(String),
    Pending,
    Failed(String),
}

/// Outcome of one target in a broadcast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BroadcastResult {
    pub target: String,
    pub state: BroadcastState,
}

fn cap_chars(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{}…", head)
    } else {
        head
    }
}

fn first_line_capped(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    cap_chars(line, max)
}

/// One summary for a broadcast: counts, then one line per target.
pub fn broadcast_summary(id: &str, results: &[BroadcastResult]) -> String {
    let answered = results
        .iter()
        .filter(|r| matches!(r.state, BroadcastState::Answered(_)))
        .count();
    let pending = results
        .iter()
        .filter(|r| matches!(r.state, BroadcastState::Pending))
        .count();
    let failed = results
        .iter()
        .filter(|r| matches!(r.state, BroadcastState::Failed(_)))
        .count();
    let mut out = format!(
        "broadcast {}: {} answered, {} pending, {} failed",
        id, answered, pending, failed
    );
    for r in results {
        out.push('\n');
        out.push_str("  ");
        out.push_str(&r.target);
        out.push_str(": ");
        match &r.state {
            BroadcastState::Answered(a) => out.push_str(&first_line_capped(a, 120)),
            BroadcastState::Pending => out.push_str("pending"),
            BroadcastState::Failed(e) => {
                out.push_str("failed: ");
                out.push_str(&first_line_capped(e, 120));
            }
        }
    }
    out
}

/// Exit code for `buffdeck-msg ask @team`: 0 when every target answered,
/// 2 when any target failed or is still pending.
pub fn broadcast_exit_code(results: &[BroadcastResult]) -> i32 {
    if results
        .iter()
        .all(|r| matches!(r.state, BroadcastState::Answered(_)))
    {
        0
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team(name: &str, targets: &[&str]) -> Team {
        Team {
            name: name.to_string(),
            targets: targets.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn strs(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn name_and_target_validation() {
        assert_eq!(validate_name(" @Reviewers ").unwrap(), "reviewers");
        assert_eq!(validate_name("qa_team-2").unwrap(), "qa_team-2");
        assert!(validate_name("").is_err());
        assert!(validate_name("@").is_err());
        assert!(validate_name("two words").is_err());
        assert!(validate_name("a,b").is_err());
        assert!(validate_name("team@x").is_err());

        let cleaned = validate_targets(&strs(&[" a3 ", "", "A3", "a4", "pc-b/a2"])).unwrap();
        assert_eq!(cleaned, strs(&["a3", "a4", "pc-b/a2"]));
        assert!(validate_targets(&[]).is_err());
        assert!(validate_targets(&strs(&["", "  "])).is_err());

        let many: Vec<String> = (0..13).map(|i| format!("a{}", i)).collect();
        let err = validate_targets(&many).unwrap_err();
        assert!(err.contains("at most 12"), "unexpected error: {}", err);
        assert!(validate_targets(&many[..12]).is_ok());

        let t = validate_team("@Reviewers", &strs(&["a3", "a4", "a3"])).unwrap();
        assert_eq!(t, team("reviewers", &["a3", "a4"]));
    }

    #[test]
    fn team_token_expansion() {
        let teams = vec![team("reviewers", &["a3", "a4", "PC-B/a2"])];
        assert!(is_team_token("@reviewers"));
        assert!(!is_team_token("@"));
        assert!(!is_team_token("a3"));

        assert_eq!(
            expand_token("@reviewers", &teams).unwrap(),
            strs(&["a3", "a4", "PC-B/a2"])
        );
        assert_eq!(
            expand_token("@REVIEWERS", &teams).unwrap(),
            strs(&["a3", "a4", "PC-B/a2"])
        );
        assert_eq!(expand_token("a1", &teams).unwrap(), strs(&["a1"]));
        assert_eq!(expand_token("  ", &teams).unwrap(), Vec::<String>::new());
        let err = expand_token("@missing", &teams).unwrap_err();
        assert!(err.contains("unknown team @missing"), "{}", err);

        // A team works anywhere a target is accepted, mixed with plain targets.
        let tokens = strs(&["a1", "@reviewers", "PC-B/a2", "A1"]);
        let expanded = expand_targets(&tokens, &teams).unwrap();
        assert_eq!(expanded, strs(&["a1", "a3", "a4", "PC-B/a2"]));

        let err = expand_targets(&strs(&["a1", "@nope"]), &teams).unwrap_err();
        assert!(err.contains("unknown team @nope"), "{}", err);

        let parsed = parse_target_list(" a3, a4  PC-B/a2 ,, ");
        assert_eq!(parsed, strs(&["a3", "a4", "PC-B/a2"]));
    }

    #[test]
    fn team_store_add_remove_and_list() {
        let mut teams: Vec<Team> = Vec::new();
        assert_eq!(team_list_text(&teams), "no teams");
        add_team(&mut teams, team("@Reviewers", &["a3", "a4"])).unwrap();
        assert_eq!(team_list_text(&teams), "@reviewers = a3,a4");
        let dup = add_team(&mut teams, team("reviewers", &["a1"])).unwrap_err();
        assert!(dup.contains("already exists"), "{}", dup);
        let bad = add_team(&mut teams, team("bad name", &["a1"])).unwrap_err();
        assert!(bad.contains("letters"), "{}", bad);
        let many: Vec<String> = (0..13).map(|i| format!("t{}", i)).collect();
        let too_many = add_team(
            &mut teams,
            team("big", &many.iter().map(|s| s.as_str()).collect::<Vec<_>>()),
        )
        .unwrap_err();
        assert!(too_many.contains("at most 12"), "{}", too_many);

        add_team(&mut teams, team("qa", &["a1", "a2"])).unwrap();
        assert_eq!(team_list_text(&teams), "@reviewers = a3,a4\n@qa = a1,a2");
        assert!(remove_team(&mut teams, "@Reviewers"));
        assert!(!remove_team(&mut teams, "reviewers"));
        assert_eq!(team_list_text(&teams), "@qa = a1,a2");
    }

    #[test]
    fn broadcast_summary_and_exit_codes() {
        let all = vec![
            BroadcastResult {
                target: "a3".into(),
                state: BroadcastState::Answered("ok".into()),
            },
            BroadcastResult {
                target: "a4".into(),
                state: BroadcastState::Answered("first line\nsecond line".into()),
            },
        ];
        let text = broadcast_summary("b1", &all);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "broadcast b1: 2 answered, 0 pending, 0 failed");
        assert_eq!(lines[1], "  a3: ok");
        assert_eq!(lines[2], "  a4: first line");
        assert_eq!(broadcast_exit_code(&all), 0);

        let long = "x".repeat(200);
        let mixed = vec![
            BroadcastResult {
                target: "a3".into(),
                state: BroadcastState::Answered("ok".into()),
            },
            BroadcastResult {
                target: "a4".into(),
                state: BroadcastState::Pending,
            },
            BroadcastResult {
                target: "PC-B/a2".into(),
                state: BroadcastState::Failed("not logged in".into()),
            },
        ];
        let text = broadcast_summary("b2", &mixed);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "broadcast b2: 1 answered, 1 pending, 1 failed");
        assert_eq!(lines[2], "  a4: pending");
        assert_eq!(lines[3], "  PC-B/a2: failed: not logged in");
        assert_eq!(broadcast_exit_code(&mixed), 2);

        let pending_only = vec![BroadcastResult {
            target: "a3".into(),
            state: BroadcastState::Pending,
        }];
        assert_eq!(broadcast_exit_code(&pending_only), 2);

        let failed_only = vec![BroadcastResult {
            target: "a3".into(),
            state: BroadcastState::Failed("offline".into()),
        }];
        let text = broadcast_summary("b3", &failed_only);
        assert!(text.contains("  a3: failed: offline"));

        let capped = broadcast_summary(
            "b4",
            &[BroadcastResult {
                target: "a3".into(),
                state: BroadcastState::Answered(long.clone()),
            }],
        );
        let line = capped.lines().nth(1).unwrap();
        let body = line.strip_prefix("  a3: ").unwrap();
        assert_eq!(body.chars().count(), 121);
        assert!(body.ends_with('…'));
    }

    #[test]
    fn serde_roundtrip() {
        let t = team("reviewers", &["a3", "PC-B/a2"]);
        let json = serde_json::to_string(&t).unwrap();
        let back: Team = serde_json::from_str(&json).unwrap();
        assert_eq!(back, t);
    }
}
