//! New-project dialog, ProjMap, send-to-PC and Desktop launch actions.

use super::*;

impl AppView {
    pub(super) fn selected_or_live_chat(&self) -> Option<ChatSummary> {
        if let Some(sel) = &self.history_selected
            && let Some(c) = self.chats.iter().find(|c| &c.key() == sel)
        {
            return Some(c.clone());
        }
        let slot = self.active_tab?;
        let live = self.live[slot].as_ref()?;
        if let Some(chat) = &live.chat
            && chat.slot == tab_account(slot)
            && !chat.is_desktop()
        {
            if let Some(c) = self
                .chats
                .iter()
                .find(|c| c.key() == chat.dir.to_string_lossy())
            {
                return Some(c.clone());
            }
            return Some(chat.clone());
        }
        None
    }

    // ------------------------------------------------------------------ project hub

    pub fn open_newproj_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.newproj_open = true;
        self.newproj_checks = None;
        self.newproj_checked_input.clear();
        self.newproj_error = None;
        self.newproj_confirm_warn = false;
        self.focus_input("newprojname", window, cx);
        cx.notify();
    }

    pub fn close_newproj_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.newproj_open = false;
        self.newproj_checks = None;
        self.newproj_checked_input.clear();
        self.newproj_error = None;
        self.newproj_confirm_warn = false;
        window.focus(&self.focus_root, cx);
        cx.notify();
    }

    /// CHECK button in the dialog: run the checks and show them, no creation.
    pub fn newproj_check_only(&mut self, cx: &mut Context<Self>) {
        let name = self.input_text("newprojname").trim().to_string();
        let idea = self.input_text("newprojidea").trim().to_string();
        let root = crate::project::projects_root();
        let checks = crate::project::preflight(&root, &name, &idea);
        self.newproj_error = checks.error.clone();
        self.newproj_checked_input = format!("{name}\n{idea}");
        self.newproj_checks = Some(checks);
        self.newproj_confirm_warn = false;
        cx.notify();
    }

    /// CREATE button / Enter in the dialog. Checks run live while typing and
    /// again here. A clean project is created at once; warnings are already in
    /// the checks card, the first click turns the button into "CREATE ANYWAY",
    /// and the next click creates the project.
    pub fn newproj_create_clicked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.input_text("newprojname").trim().to_string();
        let idea = self.input_text("newprojidea").trim().to_string();
        let root = crate::project::projects_root();
        let checks = crate::project::preflight(&root, &name, &idea);
        let warn = checks.valid
            && !checks.folder_exists
            && (!checks.similar.is_empty() || checks.machine.fit != "here");
        let valid = checks.valid && !checks.folder_exists;
        let folder_err = if checks.valid && checks.folder_exists {
            Some(format!("Folder already exists: {}", checks.path))
        } else {
            None
        };
        self.newproj_error = checks.error.clone().or(folder_err);
        self.newproj_checked_input = format!("{name}\n{idea}");
        self.newproj_checks = Some(checks);
        if !valid {
            self.newproj_confirm_warn = false;
            cx.notify();
            return;
        }
        if warn && !self.newproj_confirm_warn {
            self.newproj_confirm_warn = true;
            self.toast(
                "Checks found notes (see the dialog). Click CREATE ANYWAY to continue.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.newproj_create_now(window, &name, cx);
    }

    pub(super) fn newproj_create_now(
        &mut self,
        window: &mut Window,
        name: &str,
        cx: &mut Context<Self>,
    ) {
        let root = crate::project::projects_root();
        let res = if self.newproj_full {
            crate::project::create_project(&root, name)
        } else {
            crate::project::create_project_simple(&root, name)
        };
        match res {
            Ok(path) => {
                let path_str = path.to_string_lossy().to_string();
                let queued = self.control.request_open_folder(&path_str);
                let queued_ok = queued.get("ok").and_then(|b| b.as_bool()) == Some(true);
                bd_log!(
                    info,
                    "ui",
                    "new project {} created (full: {})",
                    path.display(),
                    self.newproj_full
                );
                self.newproj_open = false;
                self.newproj_checks = None;
                self.newproj_checked_input.clear();
                self.newproj_error = None;
                self.newproj_confirm_warn = false;
                self.clear_input("newprojname");
                self.clear_input("newprojidea");
                self.nav = Nav::Deck;
                window.focus(&self.focus_root, cx);
                self.toast(
                    format!(
                        "Created {} — opening in the next free tab",
                        stats::shorten_path(&path_str)
                    ),
                    if queued_ok { pal().lime } else { pal().amber },
                );
                cx.notify();
            }
            Err(e) => {
                self.newproj_error = Some(e.clone());
                self.toast(format!("Could not create project: {e}"), pal().rose);
                cx.notify();
            }
        }
    }

    /// Open (or focus) the ProjMap app.
    pub fn open_projmap_action(&mut self, cx: &mut Context<Self>) {
        match crate::project::open_projmap() {
            Ok(msg) => self.toast(msg, pal().cyan),
            Err(e) => self.toast(e, pal().amber),
        }
        cx.notify();
    }

    /// One-click send: put the active tab's project folder on the Lan Mouse
    /// shared clipboard, so the other PC (Windows) can paste it.
    pub fn send_to_pc_action(&mut self, cx: &mut Context<Self>) {
        if self.project_inflight {
            self.toast("Still sending the last project…", pal().muted);
            cx.notify();
            return;
        }
        let path = self
            .active_tab
            .and_then(|slot| self.live.get(slot).and_then(|l| l.as_ref()))
            .map(|l| l.cwd.clone())
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_default();
        let path = path.trim().to_string();
        if path.is_empty() || !std::path::Path::new(&path).is_dir() {
            self.toast(
                "Open the project folder in a tab first, then click SEND PC.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.project_inflight = true;
        let slot = self.project_result.clone();
        std::thread::spawn(move || {
            let out = crate::project::send_to_pc(std::path::Path::new(&path));
            if let Ok(mut g) = slot.lock() {
                *g = Some(match out {
                    Ok(msg) => (true, msg),
                    Err(e) => (false, e),
                });
            }
        });
        self.toast(
            "Putting the project folder on the shared clipboard…",
            pal().muted,
        );
        cx.notify();
    }

    /// Start the desk layout (desktop pane(s) + terminal in a 36% right column)
    /// on a background thread; `tick` shows the result toast.
    pub fn open_desk_action(&mut self, cx: &mut Context<Self>) {
        self.open_desk_run(false, cx);
    }

    /// Show the Freebuff Desktop window (beside BuffDeck on Hyprland, or as a
    /// normal window elsewhere). Used by OPEN WINDOW in DECK and HISTORY.
    pub fn show_desktop_action(&mut self, cx: &mut Context<Self>) {
        if self.desk_inflight {
            self.toast("Opening Freebuff Desktop…", pal().muted);
            cx.notify();
            return;
        }
        self.desk_inflight = true;
        let slot = self.desk_result.clone();
        std::thread::spawn(move || {
            let st = crate::desktop_pane::show();
            if let Ok(mut g) = slot.lock() {
                *g = Some(st);
            }
        });
        self.toast("Opening Freebuff Desktop…", pal().muted);
        cx.notify();
    }

    /// Opt-in: the desk layout plus a second Freebuff Desktop window with its
    /// own profile folder (DESK 2 button / `desk-two-open`). Not the default.
    pub fn open_desk_two_action(&mut self, cx: &mut Context<Self>) {
        self.open_desk_run(true, cx);
    }

    pub(super) fn open_desk_run(&mut self, second: bool, cx: &mut Context<Self>) {
        if self.desk_inflight {
            self.toast("Opening the desk layout…", pal().muted);
            cx.notify();
            return;
        }
        self.desk_inflight = true;
        let slot = self.desk_result.clone();
        let cwd = self.settings.last_cwd.trim().to_string();
        std::thread::spawn(move || {
            let dir = std::path::PathBuf::from(&cwd);
            let cwd_opt = if dir.is_dir() {
                Some(dir.as_path())
            } else {
                None
            };
            let st = if second {
                crate::desktop_pane::open_desk_second(cwd_opt)
            } else {
                crate::desktop_pane::open_desk(cwd_opt)
            };
            if let Ok(mut g) = slot.lock() {
                *g = Some(st);
            }
        });
        self.toast("Opening desk layout…", pal().muted);
        cx.notify();
    }
}
