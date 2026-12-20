//! CODE screen: folder state, file tree selection, search, goal templates, and diff selection.

use super::*;

impl AppView {
    /// Default project folder for the CODE screen: the last used folder, then
    /// the active live tab's folder.
    pub(super) fn code_default_folder(&self) -> String {
        let last = self.settings.last_cwd.trim();
        if !last.is_empty() {
            return last.to_string();
        }
        if let Some(live) = self
            .live
            .get(self.active_tab_idx())
            .and_then(|l| l.as_ref())
            && !live.cwd.trim().is_empty()
        {
            return live.cwd.clone();
        }
        String::new()
    }

    /// Keep the workspace in step with the path input. The initial render loads
    /// the default folder; OPEN and REFRESH load a new folder. Clearing the
    /// input clears the workspace. Typing a path never scans the folder until
    /// the user asks to open it.
    pub(super) fn code_sync_folder(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_text("codepath").trim().to_string();
        if !self.code_ui.initialized {
            self.code_ui.initialized = true;
            let init = if raw.is_empty() {
                self.code_default_folder()
            } else {
                raw
            };
            if !init.is_empty() {
                self.set_input_text("codepath", init.clone());
                self.code_load_folder(&init, false);
            }
            // Debug/e2e hook: prefill and start one command in the RUN tab.
            // Compiled out of release builds.
            #[cfg(not(debug_assertions))]
            let _ = cx;
            #[cfg(debug_assertions)]
            if let Ok(cmd) = std::env::var("BUFFDECK_DEV_CODE_CMD")
                && !cmd.trim().is_empty()
                && !self.code_ui.loaded_folder.is_empty()
            {
                self.set_input_text("codecmd", cmd);
                self.code_ui.tab = CodeTab::Run;
                self.code_run_start(cx);
            }
            // Debug/e2e hook: prefill the MCP add row; the e2e clicks the
            // buttons. Compiled out of release builds.
            #[cfg(debug_assertions)]
            if let Ok(v) = std::env::var("BUFFDECK_DEV_CODE_MCP")
                && let Some((name, cmd)) = v.split_once('|')
            {
                self.set_input_text("mcpname", name.trim().to_string());
                self.set_input_text("mcpcmd", cmd.trim().to_string());
            }
            // Debug/e2e hook: prefill and run one project-wide search in the
            // FILES tab. BUFFDECK_DEV_CODE_SEARCH_OPEN=1 also opens the first
            // result file. Compiled out of release builds.
            #[cfg(debug_assertions)]
            if let Ok(q) = std::env::var("BUFFDECK_DEV_CODE_SEARCH") {
                let q = q.trim().to_string();
                if !q.is_empty() && !self.code_ui.loaded_folder.is_empty() {
                    self.set_input_text("codesearch", q.clone());
                    self.code_search_run(cx);
                    let evidence = self.code_ui.search_result.as_ref().map(|r| {
                        (
                            r.total_hits,
                            r.files.len(),
                            r.truncated,
                            r.files.first().map(|f| f.path.clone()),
                        )
                    });
                    if let Some((hits, files, capped, first)) = evidence {
                        bd_log!(
                            info,
                            "code",
                            "dev search evidence: query={} hits={} files={} capped={}",
                            q,
                            hits,
                            files,
                            capped
                        );
                        let open = std::env::var("BUFFDECK_DEV_CODE_SEARCH_OPEN")
                            .ok()
                            .as_deref()
                            == Some("1");
                        if open && let Some(first) = first {
                            bd_log!(info, "code", "dev search open evidence: file={}", first);
                            self.code_select_file(&first, cx);
                        }
                    }
                }
            }
            // Debug/e2e hook: open one file in the editor, optionally replace
            // its buffer and save through the real path. Compiled out of
            // release builds.
            #[cfg(debug_assertions)]
            if let Ok(rel) = std::env::var("BUFFDECK_DEV_CODE_EDIT") {
                let rel = rel.trim().to_string();
                if !rel.is_empty() && !self.code_ui.loaded_folder.is_empty() {
                    self.code_select_file(&rel, cx);
                    let opened = self.code_edit_begin(&rel);
                    if opened && let Ok(txt) = std::env::var("BUFFDECK_DEV_CODE_EDIT_TEXT") {
                        self.set_input_text("codeedit", txt);
                    }
                    let original = self.code_ui.edit.as_ref().map(|s| s.bytes.clone());
                    let save =
                        std::env::var("BUFFDECK_DEV_CODE_EDIT_SAVE").ok().as_deref() == Some("1");
                    let mut saved = false;
                    if opened && save {
                        self.code_edit_save(cx);
                        saved = self.code_ui.edit_error.is_empty();
                    }
                    let changed = saved
                        && self
                            .code_ui
                            .edit
                            .as_ref()
                            .zip(original.as_ref())
                            .map(|(s, o)| &s.bytes != o)
                            .unwrap_or(false);
                    let err = one_line(&self.code_ui.edit_error, 90);
                    bd_log!(
                        info,
                        "code",
                        "dev edit evidence: file={} opened={} saved={} changed={} err={}",
                        rel,
                        opened,
                        saved,
                        changed,
                        err
                    );
                }
            }
            // Debug/e2e hook: load one local HTML file or loopback URL in the
            // PREVIEW tab and log evidence. Compiled out of release builds.
            #[cfg(debug_assertions)]
            if let Ok(target) = std::env::var("BUFFDECK_DEV_CODE_PREVIEW") {
                let target = target.trim().to_string();
                if !target.is_empty() && !self.code_ui.loaded_folder.is_empty() {
                    self.code_ui.tab = CodeTab::Preview;
                    self.set_input_text("codepreview", target.clone());
                    self.code_preview_refresh_candidates();
                    let ok = self.code_preview_load(cx);
                    let (kind, status, title, bytes, err) = match self.code_ui.preview_page.as_ref()
                    {
                        Some(pg) => (
                            pg.kind.as_str().to_string(),
                            pg.status.map(|s| s.to_string()).unwrap_or_default(),
                            one_line(&pg.title, 80),
                            pg.bytes,
                            one_line(&pg.error, 120),
                        ),
                        None => (
                            "none".into(),
                            String::new(),
                            String::new(),
                            0,
                            String::new(),
                        ),
                    };
                    bd_log!(
                        info,
                        "code",
                        "dev preview evidence: target={} kind={} ok={} status={} title={} bytes={} err={}",
                        target,
                        kind,
                        ok,
                        status,
                        title,
                        bytes,
                        err
                    );
                }
            }
            // Debug/e2e hook: apply one saved goal template from CODE in the
            // loaded folder. The real row click calls the same handler.
            // Compiled out of release builds.
            #[cfg(debug_assertions)]
            if !self.code_ui.dev_goal_template_done
                && let Ok(id) = std::env::var("BUFFDECK_DEV_CODE_GOAL_TEMPLATE")
            {
                let id = id.trim().to_string();
                if !id.is_empty() && !self.code_ui.loaded_folder.is_empty() {
                    self.code_ui.dev_goal_template_done = true;
                    self.code_goal_template_use(&id, cx);
                }
            }
            return;
        }
        if raw.is_empty()
            && (!self.code_ui.loaded_folder.is_empty()
                || !self.code_ui.folder.is_empty()
                || !self.code_ui.files.is_empty())
        {
            if self.code_edit_dirty() {
                self.code_edit_leave_blocked("closing the folder", cx);
                return;
            }
            self.code_clear_workspace();
        }
    }

    pub(super) fn code_clear_workspace(&mut self) {
        if !self.input_text("codesearch").is_empty() {
            self.set_input_text("codesearch", String::new());
        }
        if !self.input_text("codeedit").is_empty() {
            self.set_input_text("codeedit", String::new());
        }
        if !self.input_text("codefile").is_empty() {
            self.set_input_text("codefile", String::new());
        }
        self.code_ui.search_result = None;
        self.code_preview_reset();
        let ui = &mut self.code_ui;
        ui.edit = None;
        ui.edit_error.clear();
        ui.edit_note.clear();
        ui.new_file_note.clear();
        ui.folder.clear();
        ui.loaded_folder.clear();
        ui.files.clear();
        ui.files_error.clear();
        ui.selected_file = None;
        ui.preview = None;
        ui.git = GitStatus::default();
        ui.selected_diff = None;
        ui.diff = None;
        ui.worktrees.clear();
        ui.worktrees_error.clear();
        ui.wt_note.clear();
        ui.wt_action_error.clear();
        ui.wt_remove_armed = None;
        ui.mcp_servers.clear();
        ui.mcp_loaded_folder.clear();
        ui.mcp_error.clear();
        ui.mcp_note.clear();
        ui.mcp_add_armed = None;
        ui.mcp_remove_armed = None;
        ui.shells.terminate_all();
        ui.term_view.scroll = 0;
    }

    pub(super) fn code_load_folder(&mut self, folder: &str, keep_selection: bool) -> bool {
        let folder = folder.trim().to_string();
        let root = PathBuf::from(&folder);
        if self.code_ui.loaded_folder != folder {
            self.code_ui.search_result = None;
            if !self.input_text("codesearch").is_empty() {
                self.set_input_text("codesearch", String::new());
            }
            // A different project drops any open edit buffer and notes.
            self.code_edit_reset();
            self.code_preview_reset();
            self.code_ui.new_file_note.clear();
        }
        self.code_ui.folder = folder.clone();
        self.code_ui.loaded_folder = folder.clone();
        self.code_ui.wt_remove_armed = None;
        self.code_ui.mcp_remove_armed = None;
        self.code_ui.mcp_add_armed = None;
        self.code_ui.mcp_note.clear();
        if !keep_selection && !self.code_ui.cmd_running {
            self.code_ui.cmd_result = None;
        }
        if !root.is_dir() {
            self.code_edit_reset();
            let ui = &mut self.code_ui;
            ui.files.clear();
            ui.files_error = format!("Folder not found: {}", folder);
            ui.selected_file = None;
            ui.preview = None;
            ui.git = GitStatus::default();
            ui.selected_diff = None;
            ui.diff = None;
            ui.worktrees.clear();
            ui.worktrees_error = "No project folder open.".to_string();
            ui.mcp_servers.clear();
            ui.mcp_loaded_folder = folder.clone();
            ui.mcp_error = "Project folder not found.".to_string();
            return false;
        }
        let (files, files_error) = code::scan_tree(&root);
        self.code_ui.files = files;
        self.code_ui.files_error = files_error;
        if keep_selection {
            if let Some(sel) = self.code_ui.selected_file.clone() {
                self.code_ui.preview = Some(code::read_preview(&root, &sel));
            }
        } else {
            self.code_ui.selected_file = None;
            self.code_ui.preview = None;
        }
        let prev_diff = if keep_selection {
            self.code_ui.selected_diff.clone()
        } else {
            None
        };
        self.code_ui.git = code::git_status(&root);
        if keep_selection {
            self.code_ui.diff = prev_diff.as_deref().map(|rel| code::git_diff(&root, rel));
        } else {
            self.code_ui.selected_diff = None;
            self.code_ui.diff = None;
        }
        self.code_refresh_worktrees();
        self.code_refresh_mcp();
        true
    }

    pub(super) fn code_refresh_worktrees(&mut self) {
        let folder = self.code_ui.folder.clone();
        let root = PathBuf::from(&folder);
        if !root.is_dir() {
            self.code_ui.worktrees.clear();
            self.code_ui.worktrees_error = "No project folder open.".to_string();
            return;
        }
        match code::worktree_list(&root) {
            Ok(list) => {
                self.code_ui.worktrees = list;
                self.code_ui.worktrees_error.clear();
            }
            Err(e) => {
                self.code_ui.worktrees.clear();
                self.code_ui.worktrees_error = e;
            }
        }
    }

    pub fn code_open_clicked(&mut self, cx: &mut Context<Self>) {
        let input = self.input_text("codepath").trim().to_string();
        if input.is_empty() {
            self.toast("Enter a project folder first.", pal().amber);
            cx.notify();
            return;
        }
        if input != self.code_ui.loaded_folder
            && self.code_edit_leave_blocked("opening another folder", cx)
        {
            return;
        }
        if self.code_load_folder(&input, false) {
            self.code_ui.wt_note.clear();
            self.code_ui.wt_action_error.clear();
            self.toast(format!("Opened {}", one_line(&input, 70)), pal().lime);
        } else {
            self.toast(
                format!("Folder not found: {}", one_line(&input, 70)),
                pal().rose,
            );
        }
        cx.notify();
    }

    pub fn code_refresh_clicked(&mut self, cx: &mut Context<Self>) {
        let input = self.input_text("codepath").trim().to_string();
        let folder = if input.is_empty() {
            self.code_ui.folder.clone()
        } else {
            input
        };
        if folder.is_empty() {
            self.toast("Enter a project folder first.", pal().amber);
            cx.notify();
            return;
        }
        let ok = self.code_load_folder(&folder, true);
        self.code_ui.wt_action_error.clear();
        if ok {
            self.toast("Code workspace refreshed.", pal().lime);
        } else {
            self.toast(
                format!("Folder not found: {}", one_line(&folder, 70)),
                pal().rose,
            );
        }
        cx.notify();
    }

    /// Start a build in the open project folder from a saved goal template:
    /// a plan task plus the template tasks land on the task board for this
    /// folder. Uses the loaded folder only; never writes outside it.
    pub fn code_goal_template_use(&mut self, template_id: &str, cx: &mut Context<Self>) {
        let folder = self.code_ui.loaded_folder.trim().to_string();
        if folder.is_empty() {
            self.toast("Open a project folder first.", pal().amber);
            cx.notify();
            return;
        }
        let tpl = match crate::goal_templates::get(template_id) {
            Ok(t) => t,
            Err(e) => {
                self.toast(format!("Goal template: {}", one_line(&e, 120)), pal().rose);
                cx.notify();
                return;
            }
        };
        let project = Path::new(&folder)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let out = self
            .control
            .handle_build_from_template(&tpl.id, &folder, "", &project, "", "", 0, true, None);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let bid = out
                .get("build")
                .and_then(|b| b.get("id"))
                .and_then(|x| x.as_str())
                .unwrap_or("?");
            let n = out
                .get("template_tasks")
                .and_then(|x| x.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            self.toast(
                format!("Started build {} from {}.", bid, one_line(&tpl.name, 32)),
                pal().lime,
            );
            bd_log!(
                info,
                "code",
                "code goal template: started build={} folder={} template={} template_tasks={}",
                bid,
                folder,
                tpl.id,
                n
            );
        } else {
            let err = out
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("could not start build");
            bd_log!(
                info,
                "code",
                "code goal template failed: template={} error={}",
                tpl.id,
                one_line(err, 140)
            );
            self.toast(format!("Goal template: {}", one_line(err, 120)), pal().rose);
        }
        cx.notify();
    }

    pub fn code_select_file(&mut self, rel: &str, cx: &mut Context<Self>) {
        let root = PathBuf::from(&self.code_ui.folder);
        if !root.is_dir() {
            return;
        }
        // Choosing a file cancels a clean open edit so two files are never
        // mixed; unsaved edits block the switch until SAVE or CANCEL.
        if self.code_edit_leave_blocked("opening another file", cx) {
            return;
        }
        if self.code_ui.edit.is_some() {
            self.code_edit_reset();
        }
        self.code_ui.selected_file = Some(rel.to_string());
        self.code_ui.preview = Some(code::read_preview(&root, rel));
        cx.notify();
    }

    /// Run a project-wide text search in the loaded folder (FILES tab).
    pub fn code_search_run(&mut self, cx: &mut Context<Self>) {
        let query = self.input_text("codesearch").trim().to_string();
        if query.is_empty() {
            self.code_ui.search_result = None;
            self.toast("Type text to search for.", pal().amber);
            cx.notify();
            return;
        }
        let folder = self.code_ui.loaded_folder.trim().to_string();
        let root = PathBuf::from(&folder);
        if folder.is_empty() || !root.is_dir() {
            self.code_ui.search_result = None;
            self.toast("Open a project folder before searching.", pal().rose);
            cx.notify();
            return;
        }
        self.code_ui.search_result = Some(code::search_tree(
            &root,
            &query,
            code::CODE_MAX_SEARCH_FILES,
            code::CODE_MAX_SEARCH_HITS,
        ));
        cx.notify();
    }

    /// Clear the search text and results, and show the file tree again.
    pub fn code_search_clear(&mut self, cx: &mut Context<Self>) {
        self.set_input_text("codesearch", String::new());
        self.code_ui.search_result = None;
        cx.notify();
    }

    pub fn code_select_diff(&mut self, rel: &str, cx: &mut Context<Self>) {
        let root = PathBuf::from(&self.code_ui.folder);
        if !root.is_dir() {
            return;
        }
        self.code_ui.selected_diff = Some(rel.to_string());
        self.code_ui.diff = Some(code::git_diff(&root, rel));
        cx.notify();
    }
}
