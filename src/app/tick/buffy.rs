//! Tick phase: native Buffy control (loop folder inbox) plus live state and
//! info snapshots. Buffy drives the real app here: open/start projects, show
//! HOME / BOARD / TEAM / SETTINGS, switch old <-> ONE, select cards, ask and
//! note. Every command is verified in `state.md` before `ok` is written.

use super::super::*;
use crate::buffy_ctl::{self, ActivityRow, Command, EngineInfo, Facts, ParsedLine, ViewInfo};
use crate::views_one::OneScreen;
use std::path::{Path, PathBuf};

impl AppView {
    /// Layout and screen the app is showing right now.
    fn buffy_facts(&self) -> Facts {
        let (layout, screen) = if self.settings.one_ui {
            let screen = match self.one.screen {
                OneScreen::NeedsYou => "needs",
                OneScreen::Home => "home",
                OneScreen::Board => "board",
                OneScreen::Team => "team",
                OneScreen::Workers => "workers",
                OneScreen::Settings => "settings",
            };
            ("one", screen.to_string())
        } else {
            ("old", self.nav.key().to_string())
        };
        Facts {
            layout: Some(layout.to_string()),
            screen: Some(screen),
            selected: self.one.selected_ticket.clone(),
        }
    }

    /// Live view facts for `info.json`.
    fn buffy_view(&self) -> ViewInfo {
        let facts = self.buffy_facts();
        let engines = self
            .wb_ui
            .up_statuses
            .iter()
            .map(|s| EngineInfo {
                id: s.id.to_string(),
                label: s.label.to_string(),
                state: s.state.label().to_string(),
                action: s.action.id().to_string(),
                detail: s.detail.clone(),
            })
            .collect();
        let activity = self
            .wb_ui
            .activity
            .events
            .iter()
            .map(|e| ActivityRow {
                time: e.time.clone(),
                project: e.project.clone(),
                chat: e.chat.clone(),
                what: e.what.clone(),
                detail: e.detail.clone(),
            })
            .collect();
        ViewInfo {
            app: true,
            pid: std::process::id(),
            layout: facts.layout.unwrap_or_default(),
            screen: facts.screen.unwrap_or_default(),
            selected: self.one.selected_ticket.clone(),
            manager_model: self.settings.team_manager_model.clone(),
            assistant_model: self.settings.team_assistant_model.clone(),
            engines,
            activity,
            known: self.settings.known_dirs.clone(),
            pins: self.settings.factory_pins.clone(),
            freecode: buffy_ctl::freecode_rows(),
        }
    }

    fn buffy_write_now(
        &self,
        dir: &Path,
        st: &buffy_ctl::LoopState,
        now: &str,
    ) -> Result<(), String> {
        buffy_ctl::write_state_facts(dir, st, now, &self.buffy_facts())
    }

    /// One short live line for `ask` answers (crew state only, no secrets).
    fn buffy_extra_line(&self) -> String {
        let statuses = &self.wb_ui.up_statuses;
        if statuses.is_empty() {
            return String::new();
        }
        let ready = statuses
            .iter()
            .filter(|s| {
                s.state == crate::uptime::EngineState::Ready
                    && s.action != crate::uptime::EngineAction::None
            })
            .count();
        let plan =
            crate::views_one::team_plan(statuses, self.settings.team_manager_model == "builtin");
        let line = if plan.lead.is_empty() {
            "no free engine ready right now".to_string()
        } else {
            format!(
                "team lead {} · companion {}",
                plan.lead,
                if plan.companion.is_empty() {
                    "waiting"
                } else {
                    &plan.companion
                }
            )
        };
        format!("{} · free sources ready: {}", line, ready)
    }

    fn apply_buffy_command(
        &mut self,
        p: &ParsedLine,
        dir: &Path,
        st: &mut buffy_ctl::LoopState,
        now: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match &p.command {
            Command::Refresh => Ok(()),
            Command::Needs => {
                let stats = self.needs_task_stats;
                self.needs_write_files(&stats, crate::util::now_ms());
                Ok(())
            }
            Command::Answer { id, choice } => {
                let now_ms = crate::util::now_ms();
                self.needs_answer_by_id(id, choice, now_ms).map(|_| ())
            }
            Command::Unknown(raw) => {
                buffy_ctl::record_unsorted(dir, now, raw)?;
                Err("unknown command".to_string())
            }
            Command::Open(name) => {
                let name = buffy_ctl::clean_text(name);
                if name.is_empty() {
                    return Err("open needs a project name".to_string());
                }
                let path = buffy_ctl::find_project_in(
                    &buffy_ctl::work_root(dir),
                    &self.settings.known_dirs,
                    &name,
                )
                .ok_or_else(|| format!("project not found: {}", name))?;
                let root = path.to_string_lossy().to_string();
                self.settings.one_ui = true;
                self.settings.last_cwd = crate::config::clean_cwd(&root);
                crate::folder::touch_known_dir(
                    &mut self.settings.known_dirs,
                    &root,
                    crate::folder::known_now(),
                    crate::folder::KNOWN_DIRS_CAP,
                );
                self.save_settings();
                self.one.selected_ticket = None;
                self.one.walk_report = None;
                self.one.linted_root.clear();
                self.one.screen = OneScreen::Board;
                let display = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| name.clone());
                st.current = Some(display.clone());
                st.project = Some(path.clone());
                self.toast(format!("Opened {}.", display), pal().lime);
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &format!("current: {}", display))?;
                buffy_ctl::verify_state(dir, &format!("project: {}", path.display()))
            }
            Command::StartProject(idea) => {
                let idea = buffy_ctl::clean_text(idea);
                if idea.is_empty() {
                    return Err("start needs an idea".to_string());
                }
                self.settings.one_ui = true;
                let started = self.one_start_idea(&idea, cx)?;
                st.current = Some(started.name.clone());
                st.project = Some(started.root.clone());
                self.toast(
                    format!(
                        "{} is started · card 001 is in {} (the first step)",
                        started.name,
                        started.ticket.stage.label()
                    ),
                    pal().lime,
                );
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &format!("current: {}", started.name))?;
                buffy_ctl::verify_state(dir, "screen: board")
            }
            Command::StartNext => {
                let path = st
                    .project
                    .clone()
                    .filter(|p| p.is_dir())
                    .ok_or_else(|| "no project open".to_string())?;
                let board = crate::board::board_from_folder(&path);
                if board.tickets.is_empty() {
                    return Err(format!(
                        "no cards in {}",
                        st.current.as_deref().unwrap_or("project")
                    ));
                }
                let (label, tid) = crate::views_one::next_action(&board);
                if label == "ALL DONE" {
                    return Err("all cards are done".to_string());
                }
                if label == "ADD AN IDEA" {
                    return Err("no cards to start".to_string());
                }
                let expected = match &tid {
                    Some(id) => format!("next: {} (card {})", label, id),
                    None => format!("next: {}", label),
                };
                st.running = true;
                self.settings.one_ui = true;
                self.one.screen = OneScreen::Board;
                if let Some(id) = &tid {
                    self.one.selected_ticket = Some(id.clone());
                }
                self.save_settings();
                self.toast(expected.clone(), pal().lime);
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, "running: yes")?;
                buffy_ctl::verify_state(dir, &expected)?;
                if let Some(id) = tid {
                    buffy_ctl::verify_state(dir, &format!("selected: {}", id))?;
                }
                Ok(())
            }
            Command::Stop => {
                st.running = false;
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, "running: no")
            }
            Command::Queue(item) => {
                let item = buffy_ctl::clean_text(item);
                if item.is_empty() {
                    return Err("queue needs an item".to_string());
                }
                let path = st
                    .project
                    .clone()
                    .filter(|p| p.is_dir())
                    .ok_or_else(|| "no project open".to_string())?;
                let ticket = crate::folder::queue_ticket(&path, &item)?;
                let cards = crate::board::board_from_folder(&path).tickets.len();
                self.toast(format!("Queued card #{} in INBOX.", ticket.id), pal().cyan);
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &format!("board: {} cards", cards))?;
                buffy_ctl::verify_state(dir, &format!("project: {}", path.display()))
            }
            Command::Note(text) => {
                let text = buffy_ctl::clean_text(text);
                if text.is_empty() {
                    return Err("note needs text".to_string());
                }
                if let Some(root) = st.project.clone().filter(|p| p.is_dir()) {
                    crate::folder::add_note(&root, &text)?;
                    let context =
                        std::fs::read_to_string(root.join("context.md")).unwrap_or_default();
                    if !context.contains(&text) {
                        return Err("context.md does not show the note".to_string());
                    }
                }
                let entry = format!("{} | {}", now, text);
                st.notes.push(entry.clone());
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &entry)
            }
            Command::Park(text) => {
                let text = buffy_ctl::clean_text(text);
                if text.is_empty() {
                    return Err("park needs text".to_string());
                }
                st.park.push(text.clone());
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &text)
            }
            Command::Ask(text) => {
                let text = buffy_ctl::clean_text(text);
                if text.is_empty() {
                    return Err("ask needs text".to_string());
                }
                let extra = self.buffy_extra_line();
                let answer =
                    buffy_ctl::answer_question(dir, &text, st.project.as_deref(), st, &extra);
                st.asks.push(format!("{} | {}", now, text));
                buffy_ctl::push_answer(st, &p.id, &text, &answer);
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &format!("{} | {} => ", p.id, text))?;
                self.one.assistant_reply = answer;
                Ok(())
            }
            Command::Show(which) => {
                let which = which.trim().to_ascii_lowercase();
                let target = match which.as_str() {
                    "home" | "one" => OneScreen::Home,
                    "board" => OneScreen::Board,
                    "team" => OneScreen::Team,
                    "workers" => OneScreen::Workers,
                    "settings" => OneScreen::Settings,
                    "needs" | "needs-you" | "needs you" => OneScreen::NeedsYou,
                    "old" => {
                        self.settings.one_ui = false;
                        self.nav = Nav::Workbench;
                        self.save_settings();
                        self.toast(
                            "Old screens are on. The ONE button stays in the top bar.",
                            pal().cyan,
                        );
                        self.buffy_write_now(dir, st, now)?;
                        buffy_ctl::verify_state(dir, "layout: old")?;
                        return buffy_ctl::verify_state(dir, "screen: workbench");
                    }
                    other => {
                        return Err(format!(
                            "unknown screen: {} (home, board, team, workers, settings, needs, old, one)",
                            other
                        ));
                    }
                };
                self.settings.one_ui = true;
                self.one.screen = target;
                self.save_settings();
                self.toast(format!("ONE · {}.", which.to_uppercase()), pal().cyan);
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, "layout: one")?;
                buffy_ctl::verify_state(
                    dir,
                    &format!("screen: {}", self.buffy_facts().screen.unwrap_or_default()),
                )
            }
            Command::Select(id) => {
                let path = st
                    .project
                    .clone()
                    .filter(|p| p.is_dir())
                    .ok_or_else(|| "no project open".to_string())?;
                let board = crate::board::board_from_folder(&path);
                let want = buffy_ctl::clean_text(id);
                if want.is_empty() {
                    return Err("select needs a card id".to_string());
                }
                let needle = want.to_ascii_lowercase();
                let found = board
                    .tickets
                    .iter()
                    .find(|t| t.id.eq_ignore_ascii_case(&want))
                    .or_else(|| {
                        board.tickets.iter().find(|t| {
                            !needle.is_empty() && t.id.to_ascii_lowercase().starts_with(&needle)
                        })
                    })
                    .cloned()
                    .ok_or_else(|| format!("card not found: {}", want))?;
                self.settings.one_ui = true;
                self.one.screen = OneScreen::Board;
                self.one.selected_ticket = Some(found.id.clone());
                self.save_settings();
                self.toast(format!("Selected card #{}.", found.id), pal().cyan);
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &format!("selected: {}", found.id))
            }
        }
    }

    /// Live Freebuff CLI target (slot 0) for chat-outbox delivery.
    fn outbox_cli(&self, now_ms: i64) -> crate::buffy_agent::OutboxCli {
        let mut cli = crate::buffy_agent::OutboxCli {
            auto_allowed: self.freebuff_auto_allowed(),
            ..Default::default()
        };
        let primary_alive = self.sessions[0].is_some()
            && !self.incognito_tabs.is_set(0)
            && self.live[0].as_ref().is_some_and(|l| l.session.alive());
        let tab = if primary_alive {
            Some(0)
        } else {
            self.account_tab_live_exposed(0)
        };
        let Some(tab) = tab else {
            return cli;
        };
        let Some(sess) = self.sessions[tab].clone() else {
            return cli;
        };
        if !sess.alive() {
            return cli;
        }
        let Some(l) = self.live[tab].as_ref() else {
            return cli;
        };
        cli.live_title = l.chat_title.clone();
        cli.working = l.working;
        if l.login_screen || l.plain_login {
            return cli;
        }
        let has_ui = l.model.is_some()
            || l.chat_title.is_some()
            || l.chat.as_ref().map(|c| c.messages > 0).unwrap_or(false);
        let phase = crate::control::TabPhase::Live {
            age_ms: now_ms - sess.started_at,
            login_screen: l.login_screen,
            has_ui,
            silent_for_ms: now_ms - l.last_bytes_time,
            since_last_inject_ms: now_ms - l.last_inject_at,
        };
        cli.ready = crate::control::delivery_action(phase) == crate::control::InjectAction::Send;
        cli
    }

    /// One pass of the agent outbox deliverer: pending lines from
    /// `agent/chat-outbox.jsonl` go to the live Freebuff CLI tab through the
    /// normal injection queue; status records go to
    /// `agent/chat-outbox-status.jsonl` (append-only).
    fn deliver_agent_outbox(&mut self, dir: &Path, now: &str, now_ms: i64) -> bool {
        let fb = crate::freebuff_queue::scan();
        let cli = self.outbox_cli(now_ms);
        let ctl = self.control.clone();
        let mut inject = |text: &str| ctl.inject_agent_text(text);
        let changed = crate::buffy_agent::deliver_outbox(
            dir,
            now,
            &fb.chats,
            &cli,
            &crate::chat_activity::voice_dir(),
            &mut inject,
        );
        if changed.is_empty() {
            return false;
        }
        if let Some(last) = changed.last() {
            bd_log!(
                info,
                "buffy",
                "outbox: {} line(s) updated (last: {} {})",
                changed.len(),
                last["id"],
                last["status"]
            );
        }
        true
    }

    /// Poll the Buffy loop inbox and keep `state.md` + `info.json` fresh.
    pub(super) fn tick_buffy(
        &mut self,
        now_ms: i64,
        cx: &mut Context<Self>,
        mut dirty: bool,
    ) -> bool {
        let poll_due = self.buffy_last_ms == 0 || now_ms - self.buffy_last_ms >= 250;
        let write_due = self.buffy_write_ms == 0 || now_ms - self.buffy_write_ms >= 1000;
        if !poll_due && !write_due {
            return dirty;
        }
        if poll_due {
            self.buffy_last_ms = now_ms;
        }
        let dir = buffy_ctl::loop_dir();
        let Some(_lock) = buffy_ctl::lock_loop(&dir) else {
            return dirty;
        };
        let now = buffy_ctl::now_stamp();
        let mut st = buffy_ctl::read_state(&dir);
        // The open folder in the app is the truth; keep the snapshot in step.
        let cwd = self.settings.last_cwd.trim().to_string();
        if !cwd.is_empty() {
            let path = PathBuf::from(&cwd);
            if path.is_dir() {
                let same = st
                    .project
                    .as_ref()
                    .is_some_and(|q| crate::folder::same_root(&q.display().to_string(), &cwd));
                if !same {
                    st.current = crate::folder::directory_of(&path)
                        .ok()
                        .map(|d| d.name)
                        .or_else(|| path.file_name().map(|n| n.to_string_lossy().to_string()));
                    st.project = Some(path);
                }
            }
        }
        let mut acted = false;
        if poll_due {
            for p in buffy_ctl::pending_commands(&dir).unwrap_or_default() {
                let applied = self.apply_buffy_command(&p, &dir, &mut st, &now, cx);
                let status = match applied {
                    Ok(()) => "ok".to_string(),
                    Err(e) => format!("fail: {}", e),
                };
                if let Err(e) = buffy_ctl::record_result(&dir, &p.id, &now, &status) {
                    bd_log!(info, "buffy", "cannot write result for {}: {}", p.id, e);
                }
                if status == "ok" {
                    acted = true;
                    dirty = true;
                    bd_log!(info, "buffy", "ctl {} -> ok", p.command.name());
                } else {
                    bd_log!(info, "buffy", "ctl {} -> {}", p.command.name(), status);
                }
            }
        }
        if poll_due && self.deliver_agent_outbox(&dir, &now, now_ms) {
            acted = true;
            dirty = true;
        }
        if acted || write_due {
            self.buffy_write_ms = now_ms;
            if let Err(e) = buffy_ctl::write_state_facts(&dir, &st, &now, &self.buffy_facts()) {
                bd_log!(info, "buffy", "cannot write state.md: {}", e);
            }
            let info = buffy_ctl::info_json(&dir, &st, &now, &self.buffy_view());
            if let Err(e) = buffy_ctl::write_info_json(&dir, &info) {
                bd_log!(info, "buffy", "cannot write info.json: {}", e);
            }
            // agentview: the same state for Buffy, in one compact JSON file.
            let gate = crate::buffy_agent::Gate {
                plan_mode: false,
                freebuff_ack: self.settings.freebuff_ack,
                freebuff_auto_ack: self.settings.freebuff_automation_ack,
            };
            if let Err(e) = crate::buffy_agent::write_view(
                &dir,
                &info,
                &now,
                &gate,
                &crate::chat_activity::voice_dir(),
            ) {
                bd_log!(info, "buffy", "cannot write agent/view.json: {}", e);
            }
        }
        dirty
    }
}
