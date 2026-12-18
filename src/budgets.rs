//! Token and credit budgets with 80% / 100% threshold alerts.
//!
//! Pure logic only: settings, percent helpers, and a tracker that fires each
//! threshold once per local day (daily token budgets) or month (credit budget)
//! and resets on rollover.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BudgetSettings {
    /// Daily token budget across all accounts.
    pub daily_tokens: Option<u64>,
    /// Optional daily token budget per account slot (0..4).
    pub daily_tokens_per_account: Vec<Option<u64>>,
    /// Optional monthly credit budget.
    pub monthly_credits: Option<f64>,
    /// Show a warning line in the message box when the target account is over
    /// its daily budget (the send is still allowed).
    pub warn_before_send: bool,
}

impl BudgetSettings {
    /// Daily token limit for account `slot`, if set.
    pub fn daily_limit(&self, slot: usize) -> Option<u64> {
        self.daily_tokens_per_account.get(slot).copied().flatten()
    }

    /// True when at least one positive budget is configured.
    pub fn any_limit(&self) -> bool {
        self.daily_tokens.is_some_and(|l| l > 0)
            || self.monthly_credits.is_some_and(has_limit)
            || (0..4).any(|s| self.daily_limit(s).is_some_and(|l| l > 0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BudgetStatus {
    pub used: f64,
    pub limit: f64,
    pub percent: f64,
    pub remaining: f64,
}

/// A budget needs a positive, finite limit. Zero or negative means "no budget".
pub fn has_limit(limit: f64) -> bool {
    limit > 0.0 && limit.is_finite()
}

/// Progress of `used` against `limit`. `remaining` never goes below zero;
/// `percent` can exceed 100 when the budget is over.
pub fn status(used: f64, limit: f64) -> BudgetStatus {
    if !has_limit(limit) {
        return BudgetStatus {
            used,
            limit,
            percent: 0.0,
            remaining: 0.0,
        };
    }
    let used = if used.is_finite() { used.max(0.0) } else { 0.0 };
    BudgetStatus {
        used,
        limit,
        percent: used / limit * 100.0,
        remaining: (limit - used).max(0.0),
    }
}

/// Format an amount with a short suffix: `500`, `8.5k`, `10k`, `1.5M`.
pub fn fmt_amount(v: f64) -> String {
    let v = if v.is_finite() { v.max(0.0) } else { 0.0 };
    let scaled = |val: f64, suffix: &str| {
        let s = format!("{:.1}", val);
        let s = s.strip_suffix(".0").unwrap_or(&s);
        format!("{}{}", s, suffix)
    };
    if v >= 1_000_000.0 {
        scaled(v / 1_000_000.0, "M")
    } else if v >= 1_000.0 {
        scaled(v / 1_000.0, "k")
    } else if (v - v.round()).abs() < 0.05 {
        format!("{:.0}", v.round())
    } else {
        format!("{:.1}", v)
    }
}

/// One-line label: percent, used / limit, and remaining.
pub fn percent_text(s: &BudgetStatus) -> String {
    if !has_limit(s.limit) {
        return "no limit".to_string();
    }
    format!(
        "{:.0}% · {} / {} used · {} left",
        s.percent,
        fmt_amount(s.used),
        fmt_amount(s.limit),
        fmt_amount(s.remaining)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BudgetKind {
    DailyTokens,
    DailyAccount(usize),
    MonthlyCredits,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BudgetAlert {
    pub kind: BudgetKind,
    /// 80 or 100.
    pub threshold: u8,
    pub percent: f64,
    pub message: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Fired {
    t80: bool,
    t100: bool,
}

#[derive(Clone, Debug, Default)]
pub struct BudgetTracker {
    day: String,
    month: String,
    daily: Fired,
    accounts: Vec<Fired>,
    monthly: Fired,
}

impl BudgetTracker {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Check every configured budget at `now` (local time) and return the
    /// alerts that just crossed 80% or 100%. Each threshold fires at most once
    /// per local day (daily budgets) or month (credit budget).
    pub fn evaluate(
        &mut self,
        now: NaiveDateTime,
        daily_tokens: u64,
        per_account: &[u64],
        monthly_credits: f64,
        settings: &BudgetSettings,
    ) -> Vec<BudgetAlert> {
        let day = now.format("%Y-%m-%d").to_string();
        let month = now.format("%Y-%m").to_string();
        if self.day != day {
            self.day = day;
            self.daily = Fired::default();
            self.accounts = Vec::new();
        }
        if self.month != month {
            self.month = month;
            self.monthly = Fired::default();
        }
        if self.accounts.len() < 4 {
            self.accounts.resize(4, Fired::default());
        }

        let mut out = Vec::new();
        check(
            BudgetKind::DailyTokens,
            "Daily token budget",
            daily_tokens as f64,
            settings.daily_tokens.map(|l| l as f64),
            &mut self.daily,
            &mut out,
        );
        for (slot, acct) in self.accounts.iter_mut().enumerate() {
            let used = per_account.get(slot).copied().unwrap_or(0) as f64;
            check(
                BudgetKind::DailyAccount(slot),
                &format!("Account {} daily token budget", slot + 1),
                used,
                settings.daily_limit(slot).map(|l| l as f64),
                acct,
                &mut out,
            );
        }
        check(
            BudgetKind::MonthlyCredits,
            "Monthly credit budget",
            monthly_credits,
            settings.monthly_credits,
            &mut self.monthly,
            &mut out,
        );
        out
    }
}

fn check(
    kind: BudgetKind,
    name: &str,
    used: f64,
    limit: Option<f64>,
    fired: &mut Fired,
    out: &mut Vec<BudgetAlert>,
) {
    let Some(limit) = limit else {
        return;
    };
    if !has_limit(limit) {
        return;
    }
    let s = status(used, limit);
    let message = |threshold: u8| {
        format!(
            "{} at {:.0}% ({} of {})",
            name,
            s.percent,
            fmt_amount(used),
            fmt_amount(limit)
        ) + if threshold == 80 {
            " — 80% threshold"
        } else {
            " — budget reached"
        }
    };
    if s.percent >= 80.0 && !fired.t80 {
        fired.t80 = true;
        out.push(BudgetAlert {
            kind,
            threshold: 80,
            percent: s.percent,
            message: message(80),
        });
    }
    if s.percent >= 100.0 && !fired.t100 {
        fired.t100 = true;
        out.push(BudgetAlert {
            kind,
            threshold: 100,
            percent: s.percent,
            message: message(100),
        });
    }
}

/// True when `used` has reached `limit` (for the "warn before sending" switch).
pub fn warn_over_budget(used: u64, limit: Option<u64>) -> bool {
    matches!(limit, Some(l) if l > 0 && used >= l)
}

/// Parse the BUDGETS card inputs (daily tokens, per-account `a2=50000` pairs,
/// monthly credits) into a [`BudgetSettings`]. Empty fields clear a limit; a
/// zero per-account value clears that account.
pub fn parse_card_inputs(
    daily_raw: &str,
    acct_raw: &str,
    month_raw: &str,
    warn: bool,
    max_profiles: usize,
) -> Result<BudgetSettings, String> {
    let daily = if daily_raw.trim().is_empty() {
        None
    } else {
        match daily_raw.trim().replace([',', '_'], "").parse::<u64>() {
            Ok(v) if v > 0 => Some(v),
            _ => {
                return Err(
                    "Daily token budget must be a positive whole number (or empty for none)."
                        .into(),
                );
            }
        }
    };
    let mut per: Vec<Option<u64>> = vec![None; max_profiles.max(1)];
    let acct_clean = acct_raw.replace(" =", "=").replace("= ", "=");
    for part in acct_clean
        .split([',', ';', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let Some((k, v)) = part.split_once('=') else {
            return Err("Per-account budget must look like a2=50000, a3=80000.".into());
        };
        let key = k
            .trim()
            .trim_start_matches(['a', 'A'])
            .trim_start_matches('#');
        let Ok(n) = key.parse::<usize>() else {
            return Err(format!(
                "Bad account in '{}': use a1 to a{}.",
                part, max_profiles
            ));
        };
        if n == 0 || n > max_profiles {
            return Err(format!("Account slots are a1 to a{}.", max_profiles));
        }
        let val_raw = v.trim().replace('_', "");
        let val = if val_raw.is_empty() || val_raw == "0" {
            None
        } else {
            match val_raw.parse::<u64>() {
                Ok(x) => Some(x),
                Err(_) => return Err(format!("Bad token budget '{}' for a{}.", v.trim(), n)),
            }
        };
        per[n - 1] = val;
    }
    let monthly = if month_raw.trim().is_empty() {
        None
    } else {
        match month_raw.trim().parse::<f64>() {
            Ok(v) if v > 0.0 && v.is_finite() => Some(v),
            _ => {
                return Err(
                    "Monthly credit budget must be a positive number (or empty for none).".into(),
                );
            }
        }
    };
    Ok(BudgetSettings {
        daily_tokens: daily,
        daily_tokens_per_account: per,
        monthly_credits: monthly,
        warn_before_send: warn,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn status_handles_zero_limit_and_over_budget() {
        let s = status(72.0, 100.0);
        assert!((s.percent - 72.0).abs() < 1e-9);
        assert!((s.remaining - 28.0).abs() < 1e-9);

        let over = status(120.0, 100.0);
        assert!((over.percent - 120.0).abs() < 1e-9);
        assert_eq!(over.remaining, 0.0);

        let none = status(50.0, 0.0);
        assert_eq!(none.percent, 0.0);
        assert_eq!(none.remaining, 0.0);
        assert!(!has_limit(0.0));
        assert!(!has_limit(-5.0));
        assert!(has_limit(1.0));
    }

    #[test]
    fn fmt_amount_and_percent_text() {
        assert_eq!(fmt_amount(500.0), "500");
        assert_eq!(fmt_amount(999.0), "999");
        assert_eq!(fmt_amount(8_500.0), "8.5k");
        assert_eq!(fmt_amount(10_000.0), "10k");
        assert_eq!(fmt_amount(1_500_000.0), "1.5M");
        let text = percent_text(&status(7_200.0, 10_000.0));
        assert!(text.contains("72%"), "{}", text);
        assert!(text.contains("7.2k"), "{}", text);
        assert!(text.contains("10k"), "{}", text);
        assert!(text.contains("2.8k"), "{}", text);
        assert_eq!(percent_text(&status(5.0, 0.0)), "no limit");
    }

    #[test]
    fn alerts_fire_once_at_eighty_percent() {
        let settings = BudgetSettings {
            daily_tokens: Some(10_000),
            ..Default::default()
        };
        let mut t = BudgetTracker::new();
        let a = t.evaluate(at("2026-12-17 10:00"), 8_500, &[], 0.0, &settings);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, BudgetKind::DailyTokens);
        assert_eq!(a[0].threshold, 80);
        assert!(a[0].message.contains("85%"), "{}", a[0].message);
        assert!(a[0].message.contains("8.5k of 10k"), "{}", a[0].message);
        assert_eq!(a[0].percent, 85.0);

        let again = t.evaluate(at("2026-12-17 11:00"), 9_000, &[], 0.0, &settings);
        assert!(again.is_empty(), "no repeat alert on the same day");
    }

    #[test]
    fn jump_past_hundred_emits_eighty_then_hundred_once() {
        let settings = BudgetSettings {
            daily_tokens: Some(10_000),
            ..Default::default()
        };
        let mut t = BudgetTracker::new();
        let a = t.evaluate(at("2026-12-17 10:00"), 10_500, &[], 0.0, &settings);
        let thresholds: Vec<u8> = a.iter().map(|x| x.threshold).collect();
        assert_eq!(thresholds, vec![80, 100]);
        assert!(a[1].message.contains("105%"), "{}", a[1].message);
        let again = t.evaluate(at("2026-12-17 12:00"), 20_000, &[], 0.0, &settings);
        assert!(again.is_empty());
    }

    #[test]
    fn day_rollover_resets_daily_alerts() {
        let settings = BudgetSettings {
            daily_tokens: Some(10_000),
            ..Default::default()
        };
        let mut t = BudgetTracker::new();
        let day1 = t.evaluate(at("2026-12-17 10:00"), 10_500, &[], 0.0, &settings);
        assert_eq!(day1.len(), 2);
        let same = t.evaluate(at("2026-12-17 23:59"), 10_500, &[], 0.0, &settings);
        assert!(same.is_empty());
        let day2 = t.evaluate(at("2026-12-18 00:01"), 10_500, &[], 0.0, &settings);
        let thresholds: Vec<u8> = day2.iter().map(|x| x.threshold).collect();
        assert_eq!(
            thresholds,
            vec![80, 100],
            "alerts fire again on the new day"
        );
        let dedup = t.evaluate(at("2026-12-18 09:00"), 10_500, &[], 0.0, &settings);
        assert!(dedup.is_empty());
    }

    #[test]
    fn month_rollover_resets_credit_alerts() {
        let settings = BudgetSettings {
            monthly_credits: Some(100.0),
            ..Default::default()
        };
        let mut t = BudgetTracker::new();
        let a = t.evaluate(at("2026-12-01 10:00"), 0, &[], 85.0, &settings);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, BudgetKind::MonthlyCredits);
        assert_eq!(a[0].threshold, 80);
        let b = t.evaluate(at("2026-12-15 10:00"), 0, &[], 110.0, &settings);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].threshold, 100);
        let same = t.evaluate(at("2026-12-31 23:00"), 0, &[], 150.0, &settings);
        assert!(same.is_empty());
        let next = t.evaluate(at("2027-01-01 00:05"), 0, &[], 85.0, &settings);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].threshold, 80);
    }

    #[test]
    fn per_account_alerts_are_independent() {
        let settings = BudgetSettings {
            daily_tokens_per_account: vec![Some(1_000), Some(2_000)],
            ..Default::default()
        };
        let mut t = BudgetTracker::new();
        let a = t.evaluate(at("2026-12-17 10:00"), 0, &[900, 500], 0.0, &settings);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, BudgetKind::DailyAccount(0));
        assert_eq!(a[0].threshold, 80);
        assert!(a[0].message.contains("Account 1"), "{}", a[0].message);

        let same = t.evaluate(at("2026-12-17 10:05"), 0, &[900, 500], 0.0, &settings);
        assert!(same.is_empty());

        let b = t.evaluate(at("2026-12-17 10:10"), 0, &[900, 1_700], 0.0, &settings);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].kind, BudgetKind::DailyAccount(1));
        assert!(b[0].message.contains("Account 2"), "{}", b[0].message);
    }

    #[test]
    fn no_limits_means_no_alerts_and_warn_check() {
        let settings = BudgetSettings::default();
        assert!(!settings.any_limit());
        let mut t = BudgetTracker::new();
        let a = t.evaluate(
            at("2026-12-17 10:00"),
            999_999,
            &[999_999; 4],
            999.0,
            &settings,
        );
        assert!(a.is_empty());
        assert!(!warn_over_budget(5_000, None));
        assert!(!warn_over_budget(5_000, Some(0)));
        assert!(!warn_over_budget(4_999, Some(5_000)));
        assert!(warn_over_budget(5_000, Some(5_000)));
        assert!(warn_over_budget(5_001, Some(5_000)));
    }
    #[test]
    fn card_inputs_parse_and_reject_bad_values() {
        let b = parse_card_inputs("100000", "a2=50000, a3 = 80000", "25.5", true, 4).unwrap();
        assert_eq!(b.daily_tokens, Some(100000));
        assert_eq!(b.daily_tokens_per_account[1], Some(50000));
        assert_eq!(b.daily_tokens_per_account[2], Some(80000));
        assert_eq!(b.daily_tokens_per_account[0], None);
        assert_eq!(b.monthly_credits, Some(25.5));
        assert!(b.warn_before_send);
        let empty = parse_card_inputs("", "", "", false, 4).unwrap();
        assert!(empty.daily_tokens.is_none() && empty.monthly_credits.is_none());
        assert!(empty.daily_tokens_per_account.iter().all(|v| v.is_none()));
        assert!(parse_card_inputs("abc", "", "", false, 4).is_err());
        assert!(parse_card_inputs("", "a9=5", "", false, 4).is_err());
        assert!(parse_card_inputs("", "a2:5", "", false, 4).is_err());
        assert!(parse_card_inputs("", "", "-3", false, 4).is_err());
        let cleared = parse_card_inputs("", "a2=0", "", false, 4).unwrap();
        assert!(cleared.daily_tokens_per_account[1].is_none());
    }
}
