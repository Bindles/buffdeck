//! Account slot lifecycle, login/logout, locks and profile/theme refresh.

use super::*;

impl AppView {
    pub fn toast(&mut self, msg: impl Into<String>, color: u32) {
        self.toast = Some((msg.into(), color, now_ms()));
    }

    pub fn save_settings(&self) {
        // `buffdeck-msg team` writes teams into settings.json directly and the app
        // has no team editor, so the file is always the source of truth for teams.
        let mut s = self.settings.clone();
        s.teams = config::load_settings().teams;
        if let Err(e) = config::save_settings(&s) {
            log_settings_error(&e);
        }
    }

    pub fn refresh_profiles(&mut self, cx: &mut Context<Self>) {
        let fresh = config::detect_profiles(&self.settings);
        let changed = fresh.len() != self.profiles.len()
            || fresh.iter().zip(self.profiles.iter()).any(|(a, b)| {
                a.email != b.email
                    || a.logged_in != b.logged_in
                    || a.held != b.held
                    || a.name != b.name
            });
        if changed {
            self.profiles = fresh;
            cx.notify();
        }
    }

    /// Why a logged-out CLI account cannot start now, if the login cap is full.
    pub fn cli_login_block_reason(&self) -> Option<String> {
        let lim = crate::account_limits::effective_limits(&self.settings);
        let signed = crate::account_limits::signed_in_cli_count();
        if signed < lim.cli {
            return None;
        }
        Some(format!(
            "Freebuff CLI limit reached ({}/{}). Every plan allows {} CLI + {} Desktop account per PC. Hold or log out the current CLI account in CONFIG → CLI ACCOUNTS to sign in another.",
            signed,
            lim.cli,
            crate::account_limits::FREE_CLI_LIMIT,
            crate::account_limits::FREE_DESKTOP_LIMIT
        ))
    }

    /// Legacy "more accounts" control: the hard cap never rises now.
    pub fn toggle_more_accounts(&mut self, cx: &mut Context<Self>) {
        self.settings.more_accounts = false;
        self.save_settings();
        self.toast(
            "Freebuff cap is fixed: 1 CLI + 1 Desktop account per PC on every plan. More accounts are never unlocked.",
            pal().amber,
        );
        cx.notify();
    }

    /// True when the account slot has at least one live chat session.
    pub(super) fn account_has_live(&self, account: usize) -> bool {
        config::account_tabs(account).any(|t| {
            self.sessions[t].is_some() && self.live[t].as_ref().is_some_and(|l| l.session.alive())
        })
    }

    /// Permanently log out one CLI slot and delete its saved login.
    /// Unlike HOLD, this removes both the live and held credentials files.
    pub fn logout_cli_slot(&mut self, account: usize, cx: &mut Context<Self>) -> bool {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if self.account_has_live(account) {
            self.toast(
                format!("Stop {}'s chats before you log it out.", name),
                pal().amber,
            );
            cx.notify();
            return false;
        }
        if !self.profiles[account].logged_in && !self.profiles[account].held {
            self.toast(format!("{} is not signed in.", name), pal().muted);
            cx.notify();
            return false;
        }
        if !crate::account_limits::logout_slot(account) {
            // Part of the removal may have worked (for example the live file
            // was deleted but the held file could not be). Refresh so the UI
            // shows the real state, and say what to do next.
            self.refresh_profiles(cx);
            self.update_routes();
            let leftover = crate::account_limits::slots_with_credentials().contains(&account);
            self.toast(
                if leftover {
                    format!(
                        "Could not remove all saved login files for {}. Check folder permissions and try again.",
                        name
                    )
                } else {
                    format!("Could not log out {}.", name)
                },
                pal().rose,
            );
            cx.notify();
            return false;
        }
        self.settings.enabled_accounts[account] = false;
        if self.settings.locked_account == Some(account) {
            self.settings.locked_account = None;
        }
        let was_brain = self.settings.brain_enabled && self.brain_account_index() == account;
        if was_brain {
            self.brain_disable(cx);
        }
        if was_brain && self.night_on {
            self.night_stop("brain account logged out", cx);
        }
        self.save_settings();
        self.refresh_profiles(cx);
        self.update_routes();
        bd_log!(
            info,
            "accounts",
            "logged out {} (slot {})",
            name,
            account + 1
        );
        self.toast(
            format!("{} is logged out. Saved login removed.", name),
            pal().cyan,
        );
        cx.notify();
        true
    }

    /// Permanently log out every CLI slot and delete all held logins.
    /// Refuses while any chat is live so work is never cut off by a click.
    pub fn logout_all_cli(&mut self, cx: &mut Context<Self>) -> bool {
        self.accounts_logout_all_armed = false;
        self.account_logout_armed = None;
        let live_names: Vec<String> = (0..MAX_PROFILES)
            .filter(|a| self.account_has_live(*a))
            .map(|a| self.profiles[a].name.clone())
            .collect();
        if !live_names.is_empty() {
            self.toast(
                format!(
                    "Stop running chats before you log out all accounts: {}.",
                    live_names.join(", ")
                ),
                pal().amber,
            );
            cx.notify();
            return false;
        }
        let cleared = crate::account_limits::clear_all_logins();
        let leftovers = crate::account_limits::slots_with_credentials();
        if !leftovers.is_empty() {
            self.refresh_profiles(cx);
            self.update_routes();
            let names = leftovers
                .iter()
                .map(|s| self.profiles[*s].name.clone())
                .collect::<Vec<_>>()
                .join(", ");
            self.toast(
                format!(
                    "Could not remove all saved logins ({}). Check folder permissions and try again.",
                    names
                ),
                pal().rose,
            );
            cx.notify();
            return false;
        }
        if cleared.is_empty() {
            self.toast("No CLI logins to clear.", pal().muted);
            cx.notify();
            return false;
        }
        self.settings.enabled_accounts = [true, false, false, false];
        if let Some(slot) = self.settings.provider_slots.first_mut() {
            slot.enabled = true;
        }
        self.settings.locked_account = None;
        if self.settings.brain_enabled {
            self.brain_disable(cx);
        }
        if self.night_on {
            self.night_stop("all accounts logged out", cx);
        }
        self.save_settings();
        self.refresh_profiles(cx);
        self.update_routes();
        let n = cleared.len();
        bd_log!(
            info,
            "accounts",
            "logged out all CLI accounts ({} removed)",
            n
        );
        self.toast(
            format!(
                "{} CLI login{} removed. All CLI accounts are logged out.",
                n,
                if n == 1 { "" } else { "s" }
            ),
            pal().cyan,
        );
        cx.notify();
        true
    }

    /// Sign out a CLI account slot and keep its login safe in held-accounts.
    /// Any slot can be held; the cap is on how many are signed in at once.
    pub fn hold_cli_slot(&mut self, account: usize, cx: &mut Context<Self>) -> bool {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if !self.profiles[account].logged_in {
            self.toast(format!("{} is not signed in.", name), pal().muted);
            cx.notify();
            return false;
        }
        if self.account_has_live(account) {
            self.toast(
                format!("Stop {}'s chats before you hold it.", name),
                pal().amber,
            );
            cx.notify();
            return false;
        }
        if !crate::account_limits::hold_cli_slot(account) {
            self.toast(format!("Could not hold {}.", name), pal().rose);
            cx.notify();
            return false;
        }
        self.settings.enabled_accounts[account] = false;
        if self.settings.locked_account == Some(account) {
            self.settings.locked_account = None;
        }
        let was_brain = self.settings.brain_enabled && self.brain_account_index() == account;
        if was_brain {
            self.brain_disable(cx);
        }
        if was_brain && self.night_on {
            self.night_stop("brain account held", cx);
        }
        self.save_settings();
        self.refresh_profiles(cx);
        self.update_routes();
        bd_log!(info, "accounts", "held {} (slot {})", name, account + 1);
        self.toast(
            format!(
                "{} is signed out and held safe. Another slot can use the place now.",
                name
            ),
            pal().cyan,
        );
        cx.notify();
        true
    }

    /// Make account slot `account` the one that signs in. Any slot works: when
    /// the CLI login cap is full, the lowest signed-in slot with no live chats
    /// is held first, and this slot's held login (if any) is restored.
    pub fn use_cli_slot(
        &mut self,
        account: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if self.settings.account_locked(account) {
            self.toast(
                format!(
                    "{} is locked. Unlock it in CONFIG → CLI ACCOUNTS to use it.",
                    name
                ),
                pal().amber,
            );
            cx.notify();
            return false;
        }
        if self.profiles[account].logged_in && self.settings.account_on(account) {
            self.select_account(account, window, cx);
            return true;
        }
        let lim = crate::account_limits::effective_limits(&self.settings);
        let mut held_name: Option<String> = None;
        if !self.settings.account_on(account) {
            // Make room: hold the lowest on slot with no live chats.
            let on_slots: Vec<usize> = (0..MAX_PROFILES)
                .filter(|s| self.settings.account_on(*s))
                .collect();
            let live: Vec<bool> = (0..MAX_PROFILES)
                .map(|a| self.account_has_live(a))
                .collect();
            if on_slots.len() >= config::MAX_ENABLED_ACCOUNTS {
                let Some(victim) =
                    crate::account_limits::pick_slot_to_hold(&on_slots, &live, account)
                else {
                    self.toast(
                        format!(
                            "Only {} accounts can be on at the same time, and the on accounts have live chats. Stop one of them first.",
                            config::MAX_ENABLED_ACCOUNTS
                        ),
                        pal().amber,
                    );
                    cx.notify();
                    return false;
                };
                if !crate::account_limits::hold_cli_slot(victim) {
                    self.toast(
                        "Could not hold another slot for you.".to_string(),
                        pal().rose,
                    );
                    cx.notify();
                    return false;
                }
                self.settings.enabled_accounts[victim] = false;
                if self.settings.locked_account == Some(victim) {
                    self.settings.locked_account = None;
                }
                held_name = Some(self.profiles[victim].name.clone());
                if self.settings.brain_enabled && self.brain_account_index() == victim {
                    self.brain_disable(cx);
                }
                bd_log!(
                    info,
                    "accounts",
                    "held slot a{} to make room for a{}",
                    victim + 1,
                    account + 1
                );
            }
            self.settings.enabled_accounts[account] = true;
            self.save_settings();
        }
        if crate::account_limits::signed_in_cli_count() >= lim.cli {
            let signed = crate::account_limits::signed_in_cli_slots();
            let live: Vec<bool> = (0..MAX_PROFILES)
                .map(|a| self.account_has_live(a))
                .collect();
            let Some(victim) = crate::account_limits::pick_slot_to_hold(&signed, &live, account)
            else {
                self.toast(
                    format!(
                        "All {} CLI slots are busy. Stop one account's chats, then use {}.",
                        lim.cli, name
                    ),
                    pal().amber,
                );
                cx.notify();
                return false;
            };
            if !crate::account_limits::hold_cli_slot(victim) {
                self.toast(
                    "Could not hold another slot for you.".to_string(),
                    pal().rose,
                );
                cx.notify();
                return false;
            }
            held_name = Some(self.profiles[victim].name.clone());
            if self.settings.brain_enabled && self.brain_account_index() == victim {
                self.brain_disable(cx);
            }
            bd_log!(
                info,
                "accounts",
                "held slot a{} to make room for a{}",
                victim + 1,
                account + 1
            );
        }
        if self.profiles[account].held && !crate::account_limits::restore_cli_slot(account) {
            self.toast(
                format!("Could not restore the held login for {}.", name),
                pal().rose,
            );
            self.refresh_profiles(cx);
            cx.notify();
            return false;
        }
        self.refresh_profiles(cx);
        self.update_routes();
        let swapped = match &held_name {
            Some(h) => format!("{} held · {} is next.", h, name),
            None => format!("{} has a free place.", name),
        };
        if self.profiles[account].logged_in {
            bd_log!(info, "accounts", "{} is active ({})", name, swapped);
            self.toast(format!("{} is active. {}", name, swapped), pal().lime);
            self.select_account(account, window, cx);
            cx.notify();
            true
        } else {
            bd_log!(info, "accounts", "{} starts sign-in ({})", name, swapped);
            self.toast(format!("{} Sign in in the browser.", swapped), pal().cyan);
            self.select_account(account, window, cx);
            let ok = self.start_session(account, None, window, cx);
            cx.notify();
            ok
        }
    }

    /// Why an account slot cannot start right now (off / opt-in, or locked).
    pub fn account_block_reason(&self, account: usize) -> Option<String> {
        let name = self
            .profiles
            .get(account)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("Account {}", account + 1));
        if !self.settings.account_on(account) {
            return Some(format!(
                "{} is off (opt-in). Turn it on in CONFIG → CLI ACCOUNTS.",
                name
            ));
        }
        if self.settings.account_locked(account) {
            return Some(format!(
                "{} is locked. Unlock it in CONFIG → CLI ACCOUNTS to use it.",
                name
            ));
        }
        None
    }

    /// Turn an account slot on or off. Accounts 1 and 2 are on by default;
    /// accounts 3 and 4 are opt-in. At most `MAX_ENABLED_ACCOUNTS` are on.
    pub fn set_account_on(&mut self, account: usize, on: bool, cx: &mut Context<Self>) {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if on {
            if self.settings.account_on(account) {
                return;
            }
            let on_now = (0..MAX_PROFILES)
                .filter(|s| self.settings.account_on(*s))
                .count();
            if on_now >= config::MAX_ENABLED_ACCOUNTS {
                // Make room: turn off the lowest-numbered on account that has
                // no live chats. If both on accounts are busy, refuse.
                let swap = (0..MAX_PROFILES).find(|s| {
                    *s != account
                        && self.settings.account_on(*s)
                        && !account_tabs(*s)
                            .any(|t| self.sessions[t].is_some() || self.live[t].is_some())
                });
                let Some(off_slot) = swap else {
                    self.toast(
                        format!(
                            "Only {} accounts can be on at the same time, and the on accounts have live chats. Stop one of them first.",
                            config::MAX_ENABLED_ACCOUNTS
                        ),
                        pal().amber,
                    );
                    cx.notify();
                    return;
                };
                let off_name = self.profiles[off_slot].name.clone();
                self.settings.enabled_accounts[off_slot] = false;
                if self.settings.locked_account == Some(off_slot) {
                    self.settings.locked_account = None;
                }
                if self.settings.brain_enabled && self.brain_account_index() == off_slot {
                    self.settings.brain_enabled = false;
                    self.brain_away = false;
                    self.brain_sleeping = false;
                    self.autonomy_mark_off("Brain account signed out");
                }
                self.settings.enabled_accounts[account] = true;
                self.save_settings();
                bd_log!(
                    info,
                    "accounts",
                    "turned off {} and turned on {} (max {} on)",
                    off_name,
                    name,
                    config::MAX_ENABLED_ACCOUNTS
                );
                self.toast(
                    format!(
                        "{} is on; {} is off (only {} accounts can be on at the same time).",
                        name,
                        off_name,
                        config::MAX_ENABLED_ACCOUNTS
                    ),
                    pal().cyan,
                );
                self.apply_account_limits(cx);
                self.update_routes();
                cx.notify();
                return;
            }
            self.settings.enabled_accounts[account] = true;
            self.save_settings();
            bd_log!(info, "accounts", "turned on {}", name);
            self.toast(
                format!(
                    "{} is on. Only {} accounts can be on at the same time.",
                    name,
                    config::MAX_ENABLED_ACCOUNTS
                ),
                pal().cyan,
            );
        } else {
            if !self.settings.account_on(account) {
                return;
            }
            if account_tabs(account).any(|t| self.sessions[t].is_some() || self.live[t].is_some()) {
                self.toast(
                    format!("Stop {}'s chats before you turn it off.", name),
                    pal().amber,
                );
                cx.notify();
                return;
            }
            self.settings.enabled_accounts[account] = false;
            if self.settings.locked_account == Some(account) {
                self.settings.locked_account = None;
            }
            if self.settings.brain_enabled && self.brain_account_index() == account {
                self.settings.brain_enabled = false;
                self.brain_away = false;
                self.brain_sleeping = false;
                self.autonomy_mark_off("Brain account signed out");
            }
            self.save_settings();
            bd_log!(info, "accounts", "turned off {}", name);
            self.toast(format!("{} is off and greyed out.", name), pal().cyan);
        }
        self.apply_account_limits(cx);
        self.update_routes();
        cx.notify();
    }

    /// Lock or unlock an account slot so it cannot start by accident.
    pub fn toggle_account_lock(&mut self, account: usize, cx: &mut Context<Self>) {
        let account = account.min(MAX_PROFILES - 1);
        self.account_logout_armed = None;
        self.accounts_logout_all_armed = false;
        let name = self.profiles[account].name.clone();
        if !self.settings.account_on(account) {
            self.toast(
                format!("{} is off. Turn it on before you lock it.", name),
                pal().amber,
            );
            cx.notify();
            return;
        }
        if self.settings.locked_account == Some(account) {
            self.settings.locked_account = None;
            self.save_settings();
            bd_log!(info, "accounts", "unlocked {}", name);
            self.toast(
                format!("{} is unlocked. It can start again.", name),
                pal().cyan,
            );
        } else {
            if account_tabs(account).any(|t| self.sessions[t].is_some() || self.live[t].is_some()) {
                self.toast(
                    format!("Stop {}'s chats before you lock it.", name),
                    pal().amber,
                );
                cx.notify();
                return;
            }
            self.settings.locked_account = Some(account);
            self.save_settings();
            bd_log!(info, "accounts", "locked {}", name);
            self.toast(
                format!(
                    "{} is locked. It will not start or get messages until you unlock it.",
                    name
                ),
                pal().cyan,
            );
        }
        self.update_routes();
        cx.notify();
    }

    /// Apply the login caps after an account is turned on or off: a newly on
    /// account gets its held login back, an off account is signed out and held.
    pub(super) fn apply_account_limits(&mut self, cx: &mut Context<Self>) {
        let _ = crate::account_limits::enforce_cli(&self.settings, &[false; MAX_PROFILES]);
        self.refresh_profiles(cx);
    }

    pub fn apply_theme(&mut self, name: &str, cx: &mut Context<Self>) {
        self.settings.theme = name.to_string();
        theme::set_theme(name);
        self.save_settings();
        cx.notify();
    }

    // ------------------------------------------------------------------ inputs
}
