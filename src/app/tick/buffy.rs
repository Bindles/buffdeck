//! Tick phase: native Buffy control (loop folder inbox) plus live state and
//! info snapshots. Buffy drives the real app here: open/start projects, show
//! HOME / BOARD / TEAM / SETTINGS, switch old <-> ONE, select cards, ask and
//! note. Every command is verified in `state.md` before `ok` is written.

use super::super::*;
use crate::buffy_ctl::{self, ActivityRow, Command, EngineInfo, Facts, ParsedLine, ViewInfo};
use crate::views_one::OneScreen;
use std::path::{Path, PathBuf};

/// True when two state snapshots differ only in their timestamp lines
/// (`updated` in agent_stats.json, `at` in agents.json): no redraw is due.
pub(super) fn same_ignoring_time(a: &str, b: &str) -> bool {
    fn keep(s: &str) -> Vec<&str> {
        s.lines()
            .filter(|line| {
                let t = line.trim_start();
                !(t.starts_with("\"updated\"")
                    || t.starts_with("\"at\"")
                    || t.starts_with("updated:"))
            })
            .collect()
    }
    keep(a) == keep(b)
}

impl AppView {
    /// Layout and screen the app is showing right now, from the cached heavy
    /// scan. The ctl door uses this so it never waits for a file scan.
    fn buffy_facts(&self) -> Facts {
        self.buffy_facts_with(&self.heavy_stats, &self.heavy_view)
    }

    /// Live facts from the current agent stats and agent view.
    pub(super) fn buffy_facts_with(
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
            freecode: Vec::new(),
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
    pub(super) fn buffy_sync_cwd(&self, st: &mut buffy_ctl::LoopState) {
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

    /// Write `info.json` and `agent/view.json` from the current view on a
    /// worker thread: building the project/board snapshot scans folders.
    pub(super) fn buffy_write_snapshot_files(&self, dir: &Path, st: &buffy_ctl::LoopState, now: &str) {
        let mut info_view = self.buffy_view();
        let dir = dir.to_path_buf();
        let st = st.clone();
        let now = now.to_string();
        let gate = crate::buffy_agent::Gate {
            plan_mode: false,
            freebuff_ack: self.settings.freebuff_ack,
            freebuff_auto_ack: self.settings.freebuff_automation_ack,
        };
        let voice = crate::chat_activity::voice_dir();
        std::thread::spawn(move || {
            let t0 = std::time::Instant::now();
            info_view.freecode = buffy_ctl::freecode_rows();
            let info = buffy_ctl::info_json(&dir, &st, &now, &info_view);
            let t_info = t0.elapsed();
            if let Err(e) = buffy_ctl::write_info_json(&dir, &info) {
                bd_log!(info, "buffy", "cannot write info.json: {}", e);
            }
            if let Err(e) = crate::buffy_agent::write_view(&dir, &info, &now, &gate, &voice) {
                bd_log!(info, "buffy", "cannot write agent/view.json: {}", e);
            }
            if crate::app::tick::prof_on() {
                crate::app::tick::prof_write(&format!(
                    "snapshot info={:.1} total={:.1}",
                    t_info.as_secs_f64() * 1000.0,
                    t0.elapsed().as_secs_f64() * 1000.0
                ));
            }
        });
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
            let facts = self.buffy_facts();
            if let Err(e) = buffy_ctl::write_state_facts(&dir, &st, &now, &facts) {
                bd_log!(info, "buffy", "cannot write state.md: {}", e);
            }
            self.loop_state_text = buffy_ctl::snapshot_with(&dir, &st, &now, Some(&facts));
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
        // Most of the time there is no pending line. Skip the Freebuff queue
        // scan entirely unless the outbox is newer than its status file.
        let agent = crate::buffy_agent::agent_dir(dir);
        let outbox = agent.join(crate::buffy_agent::CHAT_OUTBOX);
        let Ok(meta) = std::fs::metadata(&outbox) else {
            return false;
        };
        if meta.len() == 0 {
            return false;
        }
        let status = agent.join(crate::buffy_agent::CHAT_OUTBOX_STATUS);
        if let (Ok(o), Ok(s)) = (meta.modified(), std::fs::metadata(&status).and_then(|m| m.modified()))
            && s >= o
        {
            return false;
        }
        let fb = crate::freebuff_queue::scan_shared();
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

    /// Poll the Buffy loop inbox and keep `state.md`, `info.json` and
    /// `agent/view.json` fresh. `state.md` is rewritten on every tick so it
    /// always shows the same facts as the screen: view open, what is running,
    /// what needs Alexandra, and the time it was written.
    pub(super) fn tick_buffy(
        &mut self,
        now_ms: i64,
        cx: &mut Context<Self>,
        mut dirty: bool,
    ) -> bool {
        // Poll the loop folder every 2 s while idle, every 1 s while work runs.
        let busy = self.any_working()
            || self
                .desktop
                .threads
                .iter()
                .any(|t| !t.archived && t.working());
        let poll_ms = if busy { 1_000 } else { 2_000 };
        let poll_due = self.buffy_last_ms == 0 || now_ms - self.buffy_last_ms >= poll_ms;
        if !poll_due {
            return dirty;
        }
        let dir = buffy_ctl::loop_dir();
        let Some(_lock) = buffy_ctl::lock_loop(&dir) else {
            return dirty;
        };
        let now = buffy_ctl::now_stamp();
        let mut st = buffy_ctl::read_state(&dir);
        // The open folder in the app is the truth; keep the snapshot in step.
        self.buffy_sync_cwd(&mut st);
        let mut acted = false;
        self.buffy_last_ms = now_ms;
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
        if self.deliver_agent_outbox(&dir, &now, now_ms) {
            acted = true;
            dirty = true;
        }
        // Heavy source scans and periodic state writes run in tick_heavy_apply.
        // After a queued loop command, refresh state.md at once from cache.
        if acted {
            self.buffy_write_ms = now_ms;
            let facts = self.buffy_facts();
            if let Err(e) = buffy_ctl::write_state_facts(&dir, &st, &now, &facts) {
                bd_log!(info, "buffy", "cannot write state.md: {}", e);
            }
            self.loop_state_text = buffy_ctl::snapshot_with(&dir, &st, &now, Some(&facts));
            self.buffy_write_snapshot_files(&dir, &st, &now);
        }
        dirty
    }
}

#[cfg(test)]
mod tests {
    use super::same_ignoring_time;

    #[test]
    fn time_stamp_only_change_is_ignored() {
        let s1 = "updated: 2026-12-31 10:00:00\nscreen: home\nrunning_now: 1\n";
        let s2 = "updated: 2026-12-31 10:00:05\nscreen: home\nrunning_now: 1\n";
        let s3 = "updated: 2026-12-31 10:00:05\nscreen: team\nrunning_now: 1\n";
        assert!(same_ignoring_time(s1, s2));
        assert!(!same_ignoring_time(s1, s3));
        let j1 = "{\n  \"updated\": \"10:00:00\",\n  \"agents\": 3\n}\n";
        let j2 = "{\n  \"updated\": \"10:00:05\",\n  \"agents\": 3\n}\n";
        let j3 = "{\n  \"updated\": \"10:00:05\",\n  \"agents\": 4\n}\n";
        assert!(same_ignoring_time(j1, j2));
        assert!(!same_ignoring_time(j1, j3));
        let v1 = "{\n  \"at\": \"10:00:00\",\n  \"pc\": \"aw\"\n}\n";
        let v2 = "{\n  \"at\": \"10:00:05\",\n  \"pc\": \"aw\"\n}\n";
        assert!(same_ignoring_time(v1, v2));
    }
}
