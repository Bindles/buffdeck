use crate::app::AppView;
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::now_ms;

impl AppView {
    /// Handle commands from `buffdeck-msg autonomy on|off|run` in the app tick.
    pub fn handle_autonomy_commands(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let commands = self.control.take_autonomy_commands();
        if commands.is_empty() {
            return;
        }
        for cmd in commands {
            let action = cmd
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match action.as_str() {
                "on" | "enable" | "start" => {
                    self.autonomy_enable(cx);
                }
                "off" | "disable" | "stop" => {
                    self.autonomy_disable(cx);
                }
                "run" | "now" => {
                    self.autonomy_run_now(cx);
                }
                "goal" | "project" => {
                    let name = cmd.get("name").and_then(|x| x.as_str()).unwrap_or("");
                    let goal = cmd
                        .get("goal")
                        .or_else(|| cmd.get("idea"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let template = cmd.get("template").and_then(|x| x.as_str()).unwrap_or("");
                    self.autonomy_goal_apply(name, goal, template, false, cx);
                }
                "limits" => {
                    let mut par = self.settings.autonomy_max_parallel;
                    let mut daily = self.settings.autonomy_daily_cap;
                    let mut bad = String::new();
                    if let Some(raw) = cmd.get("max_parallel").or_else(|| cmd.get("parallel")) {
                        match raw.as_u64() {
                            Some(v) if (1..=4).contains(&v) => par = v as u32,
                            _ => bad = "parallel limit must be 1 to 4".into(),
                        }
                    }
                    if bad.is_empty()
                        && let Some(raw) = cmd.get("daily_cap").or_else(|| cmd.get("daily"))
                    {
                        match raw.as_u64() {
                            Some(v) if (1..=999).contains(&v) => daily = v as u32,
                            _ => bad = "daily dispatch cap must be 1 to 999".into(),
                        }
                    }
                    if !bad.is_empty() {
                        let msg = format!("Autonomy limits not saved: {}", bad);
                        self.autonomy_last_action = msg.clone();
                        bd_log!(info, "autonomy", "{}", msg);
                        self.toast(msg, pal().amber);
                        self.publish_brain_status();
                        cx.notify();
                        continue;
                    }
                    let before_par = self.settings.autonomy_max_parallel;
                    let before_daily = self.settings.autonomy_daily_cap;
                    self.settings.autonomy_max_parallel = par;
                    self.settings.autonomy_daily_cap = daily;
                    self.save_settings();
                    let now = now_ms();
                    let tasks = crate::autopilot::list(None, None);
                    let after = self.autonomy_limits_sync(now, &tasks);
                    if !after.blocked {
                        self.auto_dispatch_next_ms = 0;
                    }
                    let msg = format!(
                        "Autonomy limits: max {} workers · {} dispatches/day",
                        after.max_parallel, after.daily_cap
                    );
                    self.autonomy_last_action = msg.clone();
                    bd_log!(
                        info,
                        "autonomy",
                        "limits set: parallel {} daily {} (was {} / {})",
                        after.max_parallel,
                        after.daily_cap,
                        before_par,
                        before_daily
                    );
                    self.toast(
                        msg,
                        if after.blocked {
                            pal().amber
                        } else {
                            pal().cyan
                        },
                    );
                    self.publish_brain_status();
                    cx.notify();
                }
                "schedule" => {
                    let start = cmd
                        .get("start")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let end = cmd
                        .get("end")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let parsed = if start.is_empty() && end.is_empty() {
                        Some(None)
                    } else {
                        crate::night::parse_schedule(&start, &end).map(Some)
                    };
                    let Some(parsed) = parsed else {
                        let msg = format!(
                            "Autonomy schedule not saved: use two different HH:MM times (got '{}' '{}')",
                            start, end
                        );
                        self.autonomy_last_action = msg.clone();
                        bd_log!(info, "autonomy", "{}", msg);
                        self.toast(msg, pal().amber);
                        self.publish_brain_status();
                        cx.notify();
                        continue;
                    };
                    let (start, end) = match parsed {
                        Some((s, e)) => (crate::night::fmt_hhmm(s), crate::night::fmt_hhmm(e)),
                        None => (String::new(), String::new()),
                    };
                    self.settings.autonomy_schedule_start = start.clone();
                    self.settings.autonomy_schedule_end = end.clone();
                    self.save_settings();
                    // Apply the new window on the next tick without the retry gap.
                    self.autonomy_sched_try_ms = 0;
                    self.autonomy_sched_suppressed = false;
                    if start.is_empty() {
                        self.autonomy_sched_owned = false;
                    }
                    let msg = if start.is_empty() {
                        "Autonomy schedule off".to_string()
                    } else {
                        format!("Autonomy schedule: {} → {} (local time)", start, end)
                    };
                    self.autonomy_last_action = msg.clone();
                    bd_log!(info, "autonomy", "{}", msg);
                    self.toast(msg, pal().cyan);
                    self.publish_brain_status();
                    cx.notify();
                }
                other => {
                    bd_log!(info, "autonomy", "unknown command '{}'", other);
                }
            }
        }
        self.publish_brain_status();
    }
}
