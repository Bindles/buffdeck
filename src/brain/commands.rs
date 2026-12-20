//! Brain dialog commands, prompt assist, failover and `brain` CLI commands.

use super::*;

impl AppView {
    /// Send one instruction to the brain chat. With `focus`, the dialog closes
    /// on success and the brain chat is focused; without it the brain starts
    /// quietly and the user stays where they are (CLI calls).
    pub fn brain_ask(
        &mut self,
        raw: &str,
        window: Option<&mut Window>,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let text: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let text = crate::control::truncate_chars(&text, MAX_BRAIN_TEXT_CHARS);
        if text.is_empty() {
            self.toast("Type an instruction for the brain first.", pal().amber);
            cx.notify();
            return false;
        }
        let account = self.brain_account_index();
        if !self.brain_require_login(account, cx) {
            return false;
        }
        if !self.settings.brain_enabled && !self.brain_enable(account, cx) {
            return false;
        }
        let tab = brain_tab_for(account);
        let office = ensure_office();
        let office_s = office.to_string_lossy().to_string();
        if let Some(live) = self.live.get(tab).and_then(|l| l.as_ref())
            && live.session.alive()
            && !same_folder(&live.cwd, &office_s)
        {
            let msg = format!(
                "{} has another chat running ({}). Close that chat first, or pick another account.",
                self.tab_name(tab),
                crate::stats::shorten_path(&live.cwd)
            );
            self.toast(msg.clone(), pal().amber);
            self.brain_last_note = msg;
            self.publish_brain_status();
            cx.notify();
            return false;
        }
        let need_start = !self
            .live
            .get(tab)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        if focus && window.is_some() {
            if need_start {
                if !self.brain_open_chat(window, cx) {
                    return false;
                }
            } else {
                self.brain_open_chat(None, cx);
            }
            self.brain_open = false;
        } else if need_start && !self.brain_open_chat(None, cx) {
            return false;
        }
        self.brain_sleeping = false;
        self.brain_pending.push_back(BrainQueued {
            prompt: BrainPrompt::User(text),
            at_ms: now_ms(),
        });
        self.brain_last_note = format!(
            "Instruction queued for {}",
            self.brain_profile_name(account)
        );
        bd_log!(
            info,
            "brain",
            "queued a user instruction (pending: {})",
            self.brain_pending.len()
        );
        self.publish_brain_status();
        cx.notify();
        true
    }

    /// Ask the brain account to shape a rough draft into queued prompts for
    /// `tab`. The brain adds them itself with `buffdeck-msg queue add --tab N`.
    pub fn prompt_assist_for(&mut self, tab: usize, draft: &str, cx: &mut Context<Self>) -> bool {
        let tab = tab.min(crate::config::MAX_CHAT_TABS - 1);
        let text = draft.trim();
        if text.is_empty() {
            self.toast(
                "Type a rough prompt first, then click AI ASSIST.",
                pal().amber,
            );
            cx.notify();
            return false;
        }
        let tab_label = self.tab_name(tab);
        let instruction = prompt_assist_instruction(&tab_label, tab + 1, text);
        if !self.brain_ask(&instruction, None, false, cx) {
            return false;
        }
        let account = self.brain_account_index();
        bd_log!(
            info,
            "brain",
            "prompt assist requested for {} ({})",
            tab_label,
            self.brain_profile_name(account)
        );
        self.toast(
            format!(
                "AI assistant ({}) is shaping your draft into queued prompts for {}.",
                self.brain_profile_name(account),
                tab_label
            ),
            pal().violet,
        );
        cx.notify();
        true
    }

    /// Dialog submit: read the brain box, tell the brain, close the dialog.
    pub fn brain_tell_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input_text("braintell").trim().to_string();
        if text.is_empty() {
            self.toast("Type an instruction for the brain first.", pal().amber);
            cx.notify();
            return;
        }
        if self.brain_ask(&text, Some(window), true, cx) {
            self.clear_input("braintell");
            self.brain_open = false;
            let tab = brain_tab_for(self.brain_account_index());
            self.focus_terminal(tab, window, cx);
            self.toast(
                format!(
                    "Told the brain ({}). Watch it work in the brain chat.",
                    self.brain_profile_name(self.brain_account_index())
                ),
                pal().cyan,
            );
            cx.notify();
        }
    }

    /// Run brain commands sent by `buffdeck-msg brain ...` from the app tick.
    /// Switch the brain to another signed-in idle account after a quota or
    /// login failure, keeping away/night mode going. Limited to
    /// `BRAIN_MAX_FAILOVERS` per away session. Returns true on success.
    pub(super) fn brain_failover(&mut self, reason: &str, cx: &mut Context<Self>) -> bool {
        if self.brain_failover_count >= BRAIN_MAX_FAILOVERS {
            return false;
        }
        let failed = self.brain_account_index();
        let today = crate::stats::today_tokens_by_slot(&self.chats);
        let cands: Vec<(usize, bool, bool, u64)> = (0..MAX_PROFILES)
            .map(|a| {
                let logged = self.settings.account_on(a)
                    && !self.settings.account_locked(a)
                    && self.profiles.get(a).is_some_and(|p| p.logged_in);
                let busy = account_tabs(a).any(|t| {
                    self.live
                        .get(t)
                        .and_then(|l| l.as_ref())
                        .is_some_and(|l| l.session.alive() && l.working)
                });
                (a, logged, busy, today.get(a).copied().unwrap_or(0))
            })
            .collect();
        let Some(next) = pick_failover_account(failed, &cands) else {
            return false;
        };
        let was_night = self.night_on;
        let was_away = self.brain_away;
        if !self.brain_enable_mode(next, true, cx) {
            return false;
        }
        self.brain_failover_count += 1;
        self.brain_away = was_away || was_night;
        self.brain_sleeping = false;
        self.brain_ticks = 0;
        self.brain_quota_hits = 0;
        self.brain_next_tick_ms = now_ms() + 500;
        let msg = format!(
            "Brain failover: a{} -> a{} ({}). {} is the brain now.",
            failed + 1,
            next + 1,
            reason,
            self.brain_profile_name(next)
        );
        self.brain_last_note = msg.clone();
        bd_log!(
            info,
            "brain",
            "failover a{} -> a{}: {}",
            failed + 1,
            next + 1,
            reason
        );
        let _ = crate::memory::add(
            "status",
            "",
            "buffdeck",
            &format!(
                "brain failover a{} -> a{}: {}",
                failed + 1,
                next + 1,
                reason
            ),
            now_ms(),
        );
        self.toast(msg, pal().amber);
        let cont = format!(
            "[BuffDeck brain failover] The previous brain (a{}) stopped: {}. You are the brain now. Read MORNING.md and the task list, then continue the work. Keep this reply short.",
            failed + 1,
            reason
        );
        self.brain_ask(&cont, None, false, cx);
        self.publish_brain_status();
        cx.notify();
        true
    }

    pub fn handle_brain_commands(&mut self, cx: &mut Context<Self>) {
        for cmd in self.control.take_brain_commands() {
            let action = cmd
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match action.as_str() {
                "on" | "enable" => {
                    if cmd.get("account").and_then(|v| v.as_str()) == Some("auto") {
                        if self.brain_enable_auto(cx) {
                            let account = self.brain_account_index();
                            self.toast(
                                format!(
                                    "Brain enabled on {} (auto: lowest usage today).",
                                    self.brain_profile_name(account)
                                ),
                                pal().lime,
                            );
                        }
                        continue;
                    }
                    let account = cmd
                        .get("account")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as usize)
                        .unwrap_or_else(|| self.brain_account_index());
                    if account >= MAX_PROFILES {
                        self.brain_last_note = "Brain account out of range".into();
                        continue;
                    }
                    if self.brain_enable(account, cx) {
                        self.toast(
                            format!(
                                "Brain enabled for {} ({}).",
                                self.brain_profile_name(account),
                                self.tab_name(brain_tab_for(account))
                            ),
                            pal().lime,
                        );
                    }
                }
                "off" | "disable" => {
                    self.brain_disable(cx);
                    if self.night_on {
                        self.night_stop("brain off", cx);
                    }
                    self.toast("Brain off.", pal().muted);
                }
                "night" => {
                    let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
                    self.night_set(on, cx);
                }
                "night-schedule" => {
                    let start = cmd
                        .get("start")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let end = cmd
                        .get("end")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let both = !start.is_empty() && !end.is_empty();
                    if both && crate::night::parse_schedule(&start, &end).is_none() {
                        let msg = format!(
                            "Night schedule not saved: use two different HH:MM times (got '{}' '{}')",
                            start, end
                        );
                        self.brain_last_note = msg.clone();
                        bd_log!(info, "night", "{}", msg);
                        self.toast(msg, pal().amber);
                        self.publish_brain_status();
                        cx.notify();
                        continue;
                    }
                    self.settings.night_schedule_start = start.clone();
                    self.settings.night_schedule_end = end.clone();
                    self.save_settings();
                    self.night_sched_try_ms = 0;
                    let msg = if start.is_empty() || end.is_empty() {
                        "Night schedule off".to_string()
                    } else {
                        format!("Night schedule: {} → {} (local time)", start, end)
                    };
                    self.brain_last_note = msg.clone();
                    bd_log!(info, "night", "{}", msg);
                    self.toast(msg, pal().cyan);
                    self.publish_brain_status();
                    cx.notify();
                }
                "autodispatch" => {
                    let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
                    self.settings.auto_dispatch = on;
                    self.save_settings();
                    let msg = if on {
                        "Auto-dispatch ON"
                    } else {
                        "Auto-dispatch OFF"
                    };
                    self.brain_last_note = msg.into();
                    bd_log!(info, "brain", "{}", msg);
                    self.toast(msg, if on { pal().lime } else { pal().muted });
                    self.publish_brain_status();
                    cx.notify();
                }
                "away" => {
                    let on = cmd.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
                    self.brain_set_away(on, cx);
                    if !on {
                        self.toast("Away mode OFF.", pal().muted);
                    }
                }
                "ask" | "tell" => {
                    let text = cmd.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    if self.brain_ask(text, None, false, cx) {
                        self.toast(
                            format!(
                                "Sent to the brain ({}).",
                                self.brain_profile_name(self.brain_account_index())
                            ),
                            pal().cyan,
                        );
                    }
                }
                "start" | "open" => {
                    if self.brain_open_chat(None, cx) {
                        self.toast(
                            format!(
                                "Brain chat ready: {}.",
                                self.tab_name(brain_tab_for(self.brain_account_index()))
                            ),
                            pal().cyan,
                        );
                    }
                }
                "idle" | "sleep" => self.brain_idle(cx),
                "wake" => self.brain_wake(cx),
                other => {
                    self.brain_last_note = format!("Unknown brain command: {}", other);
                    bd_log!(info, "brain", "unknown command '{}'", other);
                }
            }
        }
    }
}
