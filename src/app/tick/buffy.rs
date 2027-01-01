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
        let now_ms = crate::util::now_ms();
        let stats = crate::agent_stats::scan(now_ms);
        let view = crate::agent_view::scan(now_ms);
        self.buffy_facts_with(&stats, &view)
    }

    /// Live facts from the current agent stats and agent view (one scan per tick).
    fn buffy_facts_with(
        &self,
        stats: &crate::agent_stats::AgentStats,
        view: &crate::agent_view::AgentView,
    ) -> Facts {
        let (layout, screen) = if self.settings.one_ui {
            let screen = match self.one.screen {
                OneScreen::NeedsYou => "needs",
                OneScreen::Home => "home",
                OneScreen::Board => "board",
                OneScreen::Team => "team",
                OneScreen::Agents => "agents",
                OneScreen::Workers => "workers",
                OneScreen::Settings => "settings",
            };
            ("one", screen.to_string())
        } else {
            ("old", self.nav.key().to_string())
        };
        // Same next step the open window shows (agent stats drive the board).
        let next = {
            let cwd = self.settings.last_cwd.trim();
            let path = PathBuf::from(cwd);
            if cwd.is_empty() || !path.is_dir() {
                None
            } else {
                let board = crate::board::board_from_folder(&path);
                if board.tickets.is_empty() {
                    None
                } else {
                    let (label, tid) = crate::agent_stats::next_action(&board, stats);
                    Some(match tid {
                        Some(id) => format!("{} (card {})", label, id),
                        None => label.to_string(),
                    })
                }
            }
        };
        Facts {
            layout: Some(layout.to_string()),
            screen: Some(screen),
            selected: self.buffy_selected_row(),
            running_now: Some(stats.running_line()),
            working_now: Some(stats.working_line()),
            stuck: Some(stats.stuck_line()),
            done_chart: Some(stats.chart_line()),
            agents: Some(view.counts_line()),
            unknown_sources: Some(if view.unknown_sources.is_empty() {
                "none".to_string()
            } else {
                view.unknown_sources.join(", ")
            }),
            needs_you: Some(self.buffy_needs_line()),
            next,
        }
    }

    /// One plain line for `state.md`: what needs Alexandra right now.
    fn buffy_needs_line(&self) -> String {
        let n = self.needs.items.len();
        if n == 0 {
            return "nothing waiting".to_string();
        }
        let ids: Vec<&str> = self
            .needs
            .items
            .iter()
            .take(3)
            .map(|i| i.id.as_str())
            .collect();
        let more = if n > 3 {
            format!(" +{} more", n - 3)
        } else {
            String::new()
        };
        format!("{} waiting: {}{}", n, ids.join(", "), more)
    }

    /// Selected row on the view that is open now (None when nothing is selected).
    fn buffy_selected_row(&self) -> Option<String> {
        if self.settings.one_ui {
            match self.one.screen {
                OneScreen::NeedsYou => self
                    .needs
                    .items
                    .get(self.needs.selected)
                    .map(|i| i.id.clone()),
                OneScreen::Board => self.one.selected_ticket.clone(),
                OneScreen::Agents => self.agents_selected.clone(),
                OneScreen::Workers => self.workers_selected.clone(),
                OneScreen::Home | OneScreen::Team | OneScreen::Settings => None,
            }
        } else {
            self.one.selected_ticket.clone()
        }
    }

    /// Read-only live snapshot for `state`: what is on screen now (view,
    /// selected row, counts). It never writes loop, settings or state files.
    pub(crate) fn live_state_text(&self) -> String {
        let now_ms = crate::util::now_ms();
        let view = crate::agent_view::scan(now_ms);
        let (view_label, selected) = if self.settings.one_ui {
            let label = match self.one.screen {
                OneScreen::NeedsYou => "needs",
                OneScreen::Home => "home",
                OneScreen::Board => "board",
                OneScreen::Team => "team",
                OneScreen::Agents => "agents",
                OneScreen::Workers => "workers",
                OneScreen::Settings => "settings",
            };
            (label.to_string(), self.buffy_selected_row())
        } else {
            (
                format!("old · {}", self.nav.key()),
                self.buffy_selected_row(),
            )
        };
        let board_cards = {
            let cwd = self.settings.last_cwd.trim();
            let path = PathBuf::from(cwd);
            if cwd.is_empty() || !path.is_dir() {
                0
            } else {
                crate::board::board_from_folder(&path).tickets.len()
            }
        };
        let workers = crate::workers::scan(now_ms);
        format!(
            "view: {}\nselected: {}\ncounts: needs {} waiting · board {} cards · agents {} · workers {}\n",
            view_label,
            selected.as_deref().filter(|s| !s.is_empty()).unwrap_or("-"),
            self.needs.items.len(),
            board_cards,
            view.counts_line(),
            workers.summary_line()
        )
    }

    /// Plain name of the view the app is showing now.
    fn buffy_screen_label(&self) -> String {
        if self.settings.one_ui {
            match self.one.screen {
                OneScreen::NeedsYou => "NEEDS YOU".to_string(),
                OneScreen::Home => "HOME".to_string(),
                OneScreen::Board => "BOARD".to_string(),
                OneScreen::Team => "TEAM".to_string(),
                OneScreen::Agents => "AGENTS".to_string(),
                OneScreen::Workers => "WORKERS".to_string(),
                OneScreen::Settings => "SETTINGS".to_string(),
            }
        } else {
            format!("old layout ({})", self.nav.key())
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

    /// Keep the loop snapshot's current project in step with the open folder.
    fn buffy_sync_cwd(&self, st: &mut buffy_ctl::LoopState) {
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
    }

    /// Write `info.json` and `agent/view.json` from the current view.
    fn buffy_write_snapshot_files(&self, dir: &Path, st: &buffy_ctl::LoopState, now: &str) {
        let info = buffy_ctl::info_json(dir, st, now, &self.buffy_view());
        if let Err(e) = buffy_ctl::write_info_json(dir, &info) {
            bd_log!(info, "buffy", "cannot write info.json: {}", e);
        }
        // agentview: the same state for Buffy, in one compact JSON file.
        let gate = crate::buffy_agent::Gate {
            plan_mode: false,
            freebuff_ack: self.settings.freebuff_ack,
            freebuff_auto_ack: self.settings.freebuff_automation_ack,
        };
        if let Err(e) = crate::buffy_agent::write_view(
            dir,
            &info,
            now,
            &gate,
            &crate::chat_activity::voice_dir(),
        ) {
            bd_log!(info, "buffy", "cannot write agent/view.json: {}", e);
        }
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

    /// Run one command and return plain words for what changed. Commands that
    /// were already true say so; nothing reports `ok` without a visible effect.
    fn apply_buffy_command(
        &mut self,
        p: &ParsedLine,
        dir: &Path,
        st: &mut buffy_ctl::LoopState,
        now: &str,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        match &p.command {
            Command::Refresh => {
                self.toast("Refreshed.".to_string(), pal().cyan);
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &format!("updated: {}", now))?;
                Ok(format!(
                    "refreshed the view and state.md ({})",
                    self.buffy_screen_label()
                ))
            }
            Command::Needs => {
                let stats = self.needs_task_stats;
                self.needs_write_files(&stats, crate::util::now_ms());
                Ok(format!(
                    "wrote needs.json and stats.json ({} waiting)",
                    self.needs.items.len()
                ))
            }
            Command::Answer { id, choice } => {
                let now_ms = crate::util::now_ms();
                match self.needs_answer_by_id(id, choice, now_ms) {
                    Ok(msg) => Ok(format!("answered {} — {}", id, msg)),
                    Err(e) => Err(e),
                }
            }
            Command::Unknown(raw) => {
                buffy_ctl::record_unsorted(dir, now, raw)?;
                Err("unknown command".to_string())
            }
            Command::State => Ok(self.live_state_text().trim_end().to_string()),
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
                let was = (
                    self.settings.one_ui,
                    self.one.screen,
                    self.settings.last_cwd.clone(),
                    self.one.selected_ticket.clone(),
                );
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
                buffy_ctl::verify_state(dir, &format!("project: {}", path.display()))?;
                let same = was.0
                    && was.1 == OneScreen::Board
                    && crate::folder::same_root(&was.2, &self.settings.last_cwd)
                    && was.3.is_none();
                if same {
                    Ok(format!(
                        "already on BOARD with {} (nothing changed)",
                        display
                    ))
                } else {
                    Ok(format!("opened {} · view BOARD", display))
                }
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
                buffy_ctl::verify_state(dir, "screen: board")?;
                Ok(format!(
                    "started {} · card #{} in {} · view BOARD",
                    started.name,
                    started.ticket.id,
                    started.ticket.stage.label()
                ))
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
                let stats = crate::agent_stats::scan(crate::util::now_ms());
                let (label, tid) = crate::agent_stats::next_action(&board, &stats);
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
                let was = (
                    st.running,
                    self.settings.one_ui && self.one.screen == OneScreen::Board,
                    self.one.selected_ticket.clone(),
                );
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
                if let Some(id) = &tid {
                    buffy_ctl::verify_state(dir, &format!("selected: {}", id))?;
                }
                let same_card = match &tid {
                    Some(id) => was.2.as_deref() == Some(id.as_str()),
                    None => was.2.is_none(),
                };
                if was.0 && was.1 && same_card {
                    Ok(format!("already running · {} (nothing changed)", expected))
                } else {
                    Ok(format!("loop running · {}", expected))
                }
            }
            Command::Stop => {
                let was_running = st.running;
                st.running = false;
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, "running: no")?;
                if was_running {
                    Ok("loop stopped (running: yes -> no)".to_string())
                } else {
                    Ok("already stopped (nothing changed)".to_string())
                }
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
                buffy_ctl::verify_state(dir, &format!("project: {}", path.display()))?;
                Ok(format!(
                    "queued card #{} in INBOX ({} cards on board)",
                    ticket.id, cards
                ))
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
                buffy_ctl::verify_state(dir, &entry)?;
                if st.project.clone().filter(|p| p.is_dir()).is_some() {
                    Ok("note added to state.md and context.md".to_string())
                } else {
                    Ok("note added to state.md (no project open)".to_string())
                }
            }
            Command::Park(text) => {
                let text = buffy_ctl::clean_text(text);
                if text.is_empty() {
                    return Err("park needs text".to_string());
                }
                let already = st.park.iter().any(|p| p == &text);
                if !already {
                    st.park.push(text.clone());
                }
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &text)?;
                if already {
                    Ok(format!("already parked: {} (nothing changed)", text))
                } else {
                    Ok(format!("parked: {}", text))
                }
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
                self.one.assistant_reply = answer.clone();
                let first = answer
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("");
                let preview: String = first.chars().take(72).collect();
                Ok(format!(
                    "answered in assistant panel · saved to state.md: {}",
                    preview
                ))
            }
            Command::Show(which) => {
                let which = which.trim().to_ascii_lowercase();
                let was_label = self.buffy_screen_label();
                let target = match which.as_str() {
                    "home" | "one" => OneScreen::Home,
                    "board" => OneScreen::Board,
                    "team" => OneScreen::Team,
                    "agents" | "agent" => OneScreen::Agents,
                    "workers" | "jobs" => OneScreen::Workers,
                    "settings" => OneScreen::Settings,
                    "needs" | "needs-you" | "needs you" => OneScreen::NeedsYou,
                    "old" => {
                        let was_old = !self.settings.one_ui && matches!(self.nav, Nav::Workbench);
                        self.settings.one_ui = false;
                        self.nav = Nav::Workbench;
                        self.save_settings();
                        self.toast(
                            "Old screens are on. The ONE button stays in the top bar.",
                            pal().cyan,
                        );
                        self.buffy_write_now(dir, st, now)?;
                        buffy_ctl::verify_state(dir, "layout: old")?;
                        buffy_ctl::verify_state(dir, "screen: workbench")?;
                        return Ok(if was_old {
                            "already on the old layout (nothing changed)".to_string()
                        } else {
                            format!("layout changed: {} -> old workbench", was_label)
                        });
                    }
                    other => {
                        return Err(format!(
                            "unknown screen: {} (home, board, team, agents, workers, jobs, settings, needs, old, one)",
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
                )?;
                let next_label = self.buffy_screen_label();
                if next_label == was_label {
                    Ok(format!("already on {} (nothing changed)", next_label))
                } else {
                    Ok(format!("view changed: {} -> {}", was_label, next_label))
                }
            }
            Command::Select(id) => {
                let want = buffy_ctl::clean_text(id);
                if want.is_empty() {
                    return Err("select needs a row id".to_string());
                }
                // NEEDS YOU row id: select that row and show NEEDS YOU.
                if self.needs.items.iter().any(|i| i.id == want) {
                    let was = self.settings.one_ui
                        && self.one.screen == OneScreen::NeedsYou
                        && self
                            .needs
                            .items
                            .get(self.needs.selected)
                            .map(|i| i.id.as_str())
                            == Some(want.as_str());
                    self.settings.one_ui = true;
                    self.one.screen = OneScreen::NeedsYou;
                    let _ = self.needs.select_by_id(&want);
                    self.save_settings();
                    self.toast(format!("Selected row {}.", want), pal().cyan);
                    self.buffy_write_now(dir, st, now)?;
                    buffy_ctl::verify_state(dir, &format!("selected: {}", want))?;
                    return Ok(if was {
                        format!(
                            "already selected row {} on NEEDS YOU (nothing changed)",
                            want
                        )
                    } else {
                        format!("selected row {} on NEEDS YOU", want)
                    });
                }
                // WORKERS row id (`one-workers-row-<n>-<lane>`): select the
                // slot by row id, slot id or slot name and show WORKERS.
                let worker_view = self.settings.one_ui && self.one.screen == OneScreen::Workers;
                if worker_view || want.starts_with("one-workers-row-") {
                    let snap = crate::workers::scan(crate::util::now_ms());
                    let found = snap.slots.iter().enumerate().find_map(|(i, slot)| {
                        let rid = crate::views_one::workers::row_id(i, slot);
                        if rid.eq_ignore_ascii_case(&want)
                            || slot.id.eq_ignore_ascii_case(&want)
                            || slot.name.eq_ignore_ascii_case(&want)
                        {
                            Some((rid, slot.name.clone()))
                        } else {
                            None
                        }
                    });
                    if let Some((rid, name)) = found {
                        let was =
                            worker_view && self.workers_selected.as_deref() == Some(rid.as_str());
                        self.settings.one_ui = true;
                        self.one.screen = OneScreen::Workers;
                        self.workers_selected = Some(rid.clone());
                        self.save_settings();
                        self.toast(format!("Selected worker row {}.", rid), pal().cyan);
                        self.buffy_write_now(dir, st, now)?;
                        buffy_ctl::verify_state(dir, &format!("selected: {}", rid))?;
                        return Ok(if was {
                            format!("already selected row {} on WORKERS (nothing changed)", rid)
                        } else {
                            format!("selected row {} on WORKERS ({})", rid, name)
                        });
                    }
                    if want.starts_with("one-workers-row-") {
                        return Err(format!("row not found: {}", want));
                    }
                }
                // BOARD card id.
                let path = st
                    .project
                    .clone()
                    .filter(|p| p.is_dir())
                    .ok_or_else(|| "no project open".to_string())?;
                let board = crate::board::board_from_folder(&path);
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
                let was_selected = self.settings.one_ui
                    && self.one.screen == OneScreen::Board
                    && self.one.selected_ticket.as_deref() == Some(found.id.as_str());
                self.settings.one_ui = true;
                self.one.screen = OneScreen::Board;
                self.one.selected_ticket = Some(found.id.clone());
                self.save_settings();
                self.toast(format!("Selected card #{}.", found.id), pal().cyan);
                self.buffy_write_now(dir, st, now)?;
                buffy_ctl::verify_state(dir, &format!("selected: {}", found.id))?;
                if was_selected {
                    Ok(format!(
                        "already selected card #{} on BOARD (nothing changed)",
                        found.id
                    ))
                } else {
                    Ok(format!("selected card #{} on BOARD", found.id))
                }
            }
        }
    }

    /// Run one command from the live control door now, on the UI thread.
    /// Returns the reply for the HTTP caller; `state.md`, `info.json` and
    /// `agent/view.json` are written before the reply goes out.
    pub(crate) fn live_command(
        &mut self,
        text: &str,
        cx: &mut Context<Self>,
    ) -> crate::control::LiveReply {
        let parsed_cmd = buffy_ctl::parse_command(text);
        // `state` is read-only: answer the short state block and return
        // before taking the loop lock or writing any file.
        if matches!(&parsed_cmd, Command::State) {
            let brief = crate::buffy_ctl::state_brief(&buffy_ctl::loop_dir());
            return crate::control::LiveReply {
                ok: true,
                line: "state".to_string(),
                answer: Some(brief),
                error: None,
            };
        }
        let dir = buffy_ctl::loop_dir();
        let fail = |e: String| crate::control::LiveReply {
            ok: false,
            line: String::new(),
            answer: None,
            error: Some(e),
        };
        let Some(_lock) = buffy_ctl::lock_loop(&dir) else {
            return fail("BuffDeck is busy right now; try again".to_string());
        };
        let now = buffy_ctl::now_stamp();
        let id = match buffy_ctl::append_command(&dir, text, &now) {
            Ok(id) => id,
            Err(e) => return fail(e),
        };
        let mut st = buffy_ctl::read_state(&dir);
        self.buffy_sync_cwd(&mut st);
        let parsed = ParsedLine {
            id: id.clone(),
            time: now.clone(),
            text: buffy_ctl::clean_text(text),
            command: parsed_cmd,
        };
        let applied = self.apply_buffy_command(&parsed, &dir, &mut st, &now, cx);
        let (ok, status) = match &applied {
            Ok(change) => (true, format!("ok: {}", change)),
            Err(e) => (false, format!("fail: {}", e)),
        };
        if let Err(e) = buffy_ctl::record_result(&dir, &id, &now, &status) {
            bd_log!(info, "buffy", "cannot write result for {}: {}", id, e);
        }
        bd_log!(
            info,
            "buffy",
            "live ctl {} -> {}",
            parsed.command.name(),
            status
        );
        if ok {
            self.buffy_write_ms = crate::util::now_ms();
            if let Err(e) = buffy_ctl::write_state_facts(&dir, &st, &now, &self.buffy_facts()) {
                bd_log!(info, "buffy", "cannot write state.md: {}", e);
            }
            self.buffy_write_snapshot_files(&dir, &st, &now);
        }
        let answer = if ok {
            buffy_ctl::find_answer(&dir, &id)
        } else {
            None
        };
        // Repaint now so the reply matches what is on screen.
        cx.notify();
        let line = buffy_ctl::find_result(&dir, &id)
            .unwrap_or_else(|| format!("- {} | {} | {}", id, now, status));
        crate::control::LiveReply {
            ok,
            line,
            answer,
            error: None,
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

    /// Cheap identity of the view facts that `state.md` shows: layout, screen,
    /// selected row, open folder, tab and list sizes. No file or scan work.
    fn buffy_ui_sig(&self) -> String {
        let (layout, screen) = if self.settings.one_ui {
            let screen = match self.one.screen {
                OneScreen::NeedsYou => "needs",
                OneScreen::Home => "home",
                OneScreen::Board => "board",
                OneScreen::Team => "team",
                OneScreen::Agents => "agents",
                OneScreen::Workers => "workers",
                OneScreen::Settings => "settings",
            };
            ("one", screen)
        } else {
            ("old", self.nav.key())
        };
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            layout,
            screen,
            self.buffy_selected_row().unwrap_or_default(),
            self.settings.last_cwd.trim(),
            self.active_tab.map(|t| t as i64).unwrap_or(-1),
            self.needs.items.len(),
            self.live_count(),
            self.working_count(),
            self.chats.len(),
            self.settings.known_dirs.len(),
        )
    }

    /// File stamp `(mtime_ns, len)`; `(0, 0)` when the file is missing.
    fn file_stamp(path: &Path) -> (u64, u64) {
        match std::fs::metadata(path) {
            Ok(m) => (
                m.modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0),
                m.len(),
            ),
            Err(_) => (0, 0),
        }
    }

    /// Poll the Buffy loop inbox and keep `state.md`, `info.json` and
    /// `agent/view.json` fresh. Work is event-driven: file metadata checks run
    /// each poll, but file reads, scans, snapshot writes and the dashboard
    /// refresh run only when a command, the outbox file, the view facts or the
    /// clock minute changed, or on a slow heartbeat.
    pub(super) fn tick_buffy(
        &mut self,
        now_ms: i64,
        cx: &mut Context<Self>,
        mut dirty: bool,
    ) -> bool {
        let poll_due = self.buffy_last_ms == 0 || now_ms - self.buffy_last_ms >= 250;
        if !poll_due {
            return dirty;
        }
        self.buffy_last_ms = now_ms;
        let first = self.buffy_write_ms == 0;
        let dir = buffy_ctl::loop_dir();
        let cmd_path = buffy_ctl::commands_path(&dir);
        let outbox_path = crate::buffy_agent::chat_outbox_path(&dir);
        let cmd_stamp = Self::file_stamp(&cmd_path);
        let outbox_stamp = Self::file_stamp(&outbox_path);
        let cmd_changed = first || cmd_stamp != self.buffy_cmd_stamp;
        let outbox_changed = first || outbox_stamp != self.buffy_outbox_stamp;
        let ui = self.buffy_ui_sig();
        let ui_changed = first || ui != self.buffy_ui_sig;
        let minute = hour_of(now_ms) * 60 + local_minute(now_ms);
        let minute_changed = minute != self.last_minute;
        let heartbeat = first || now_ms.saturating_sub(self.buffy_write_ms) >= 60_000;
        let data_due = dirty && now_ms.saturating_sub(self.buffy_write_ms) >= 2_000;
        let has_outbox = outbox_stamp != (0, 0);
        let live_outbox = has_outbox && self.live.iter().flatten().any(|l| l.session.alive());
        let outbox_due = outbox_changed || live_outbox;
        let need_snapshot = ui_changed || minute_changed || heartbeat || data_due;
        if !cmd_changed && !outbox_due && !need_snapshot {
            return dirty;
        }
        let Some(_lock) = buffy_ctl::lock_loop(&dir) else {
            return dirty;
        };
        let now = buffy_ctl::now_stamp();
        let mut st = buffy_ctl::read_state(&dir);
        // The open folder in the app is the truth; keep the snapshot in step.
        self.buffy_sync_cwd(&mut st);
        let mut acted = false;
        if cmd_changed {
            for p in buffy_ctl::pending_commands(&dir).unwrap_or_default() {
                let applied = self.apply_buffy_command(&p, &dir, &mut st, &now, cx);
                let (ok, status) = match applied {
                    Ok(change) => (true, format!("ok: {}", change)),
                    Err(e) => (false, format!("fail: {}", e)),
                };
                if let Err(e) = buffy_ctl::record_result(&dir, &p.id, &now, &status) {
                    bd_log!(info, "buffy", "cannot write result for {}: {}", p.id, e);
                }
                if ok {
                    acted = true;
                    dirty = true;
                }
                bd_log!(info, "buffy", "ctl {} -> {}", p.command.name(), status);
            }
            self.buffy_cmd_stamp = Self::file_stamp(&cmd_path);
        }
        if outbox_due {
            if self.deliver_agent_outbox(&dir, &now, now_ms) {
                acted = true;
                dirty = true;
            }
            self.buffy_outbox_stamp = Self::file_stamp(&outbox_path);
        }
        if need_snapshot || acted {
            // One stats read and one agent view read per snapshot (2 s source
            // cache); ONE receives these same readings in one snapshot.
            let stats = crate::agent_stats::scan(now_ms);
            let view = crate::agent_view::scan(now_ms);
            let facts = self.buffy_facts_with(&stats, &view);
            if let Err(e) = buffy_ctl::write_state_facts(&dir, &st, &now, &facts) {
                bd_log!(info, "buffy", "cannot write state.md: {}", e);
            }
            // agent_stats.json: legacy readers can still use this state file;
            // a change repaints without a slow loop.
            match crate::agent_stats::write_state(&dir, &stats, now_ms) {
                Ok(text) => {
                    if text != self.agents_state_text {
                        self.agents_state_text = text;
                        dirty = true;
                    }
                }
                Err(e) => bd_log!(info, "buffy", "cannot write agent_stats.json: {}", e),
            }
            // agents.json: keep the legacy control file; a change repaints the
            // screen without a slow loop.
            match crate::agent_view::write_state(&dir, &view) {
                Ok(text) => {
                    if text != self.agent_view_text {
                        self.agent_view_text = text;
                        dirty = true;
                    }
                }
                Err(e) => bd_log!(info, "buffy", "cannot write agents.json: {}", e),
            }
            self.buffy_write_snapshot_files(&dir, &st, &now);
            self.refresh_dashboard(now_ms, stats, view, &dir);
            self.buffy_write_ms = now_ms;
            self.buffy_ui_sig = self.buffy_ui_sig();
            if ui_changed || minute_changed || acted {
                dirty = true;
            }
        }
        dirty
    }
}
