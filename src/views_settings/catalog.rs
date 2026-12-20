//! Background CONFIG state: health-check and CLI-version catalog snapshot,
//! CLI update and rollback, the optional daily update check, and the CHECKUP
//! card.

use gpui_kit::*;
use std::sync::atomic::Ordering;

use crate::app::AppView;
use crate::config::{self, MAX_PROFILES};
use crate::theme::{hx, hxa, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

/// Background health-check and CLI-version snapshot for CONFIG.
#[derive(Clone, Debug, Default)]
pub(super) struct Catalog {
    pub(super) installed: Option<String>,
    pub(super) manifest: Option<crate::cli_release::CliRelease>,
    pub(super) manifest_err: Option<String>,
    pub(super) rows: Vec<crate::checks::CheckRow>,
    pub(super) at: i64,
}

/// Download, verify, unpack, and swap the CLI binary for `manifest` (item 23).
fn do_cli_update(manifest: &crate::cli_release::CliRelease) -> String {
    let cli_bin = config::cli_bin();
    let dir = cli_bin
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(config::default_cli_dir);
    let tmp = std::env::temp_dir().join(format!("buffdeck-cli-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    if let Err(e) = std::fs::create_dir_all(&tmp) {
        return format!("err: cannot create temp folder: {}", e);
    }
    let tgz = tmp.join("cli.tgz");
    let res = (|| -> Result<String, String> {
        let out = std::process::Command::new("curl")
            .args(["-fsSL", "--max-time", "240", "-o"])
            .arg(&tgz)
            .arg(&manifest.url)
            .output()
            .map_err(|e| format!("could not run curl: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "download failed: {}",
                one_line(&String::from_utf8_lossy(&out.stderr), 160)
            ));
        }
        crate::cli_release::verify_file(&tgz, &manifest.sha256)?;
        let unpack = |flag: &str| {
            std::process::Command::new("tar")
                .arg(flag)
                .arg(&tgz)
                .arg("-C")
                .arg(&tmp)
                .output()
        };
        let ok = unpack("-xzf").map(|o| o.status.success()).unwrap_or(false)
            || unpack("-xJf").map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            return Err("could not unpack the CLI archive".into());
        }
        let new_bin = tmp.join("freebuff");
        if !new_bin.is_file() {
            return Err("the archive does not contain freebuff".into());
        }
        let _ = std::fs::create_dir_all(&dir);
        let wasm = tmp.join("tree-sitter.wasm");
        if wasm.is_file() {
            let _ = std::fs::copy(&wasm, dir.join("tree-sitter.wasm"));
        }
        crate::cli_release::swap_with_prev(&new_bin, &cli_bin)?;
        crate::platform::make_executable(&cli_bin);
        let _ = std::fs::remove_file(config::buffdeck_home().join("cli_version.json"));
        Ok(format!(
            "ok: Freebuff CLI v{} installed; the old binary is kept as freebuff.prev.",
            manifest.version
        ))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    match res {
        Ok(m) => m,
        Err(e) => format!("err: CLI update failed: {}", e),
    }
}

/// One background check for the optional daily CLI update banner.
pub(super) fn do_cli_auto_check() -> Option<String> {
    let manifest = crate::cli_release::load_manifest().ok()?;
    let home = config::buffdeck_home();
    let cli = config::cli_bin();
    let installed = crate::cli_release::cached_version(
        &home.join("cli_version.json"),
        &cli,
        crate::cli_release::VERSION_CACHE_TTL_MS,
        now_ms(),
    );
    if installed
        .as_deref()
        .is_none_or(|v| crate::cli_release::is_newer(v, &manifest.version))
    {
        Some(format!(
            "CLI update available: v{} (installed {})",
            manifest.version,
            installed.unwrap_or_else(|| "unknown".into())
        ))
    } else {
        None
    }
}

impl AppView {
    pub(super) fn catalog_snapshot(&self) -> Option<Catalog> {
        self.settings_ui.catalog.lock().ok().and_then(|g| g.clone())
    }

    /// Timestamp of the cached catalog without cloning its rows (tick path).
    pub(super) fn catalog_at(&self) -> i64 {
        self.settings_ui
            .catalog
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|c| c.at))
            .unwrap_or(0)
    }

    /// Start one background refresh of the CLI version, release manifest, and
    /// health checks when the cached snapshot is missing or older than 15 s.
    pub(super) fn ensure_catalog_refresh(&mut self) {
        let now = now_ms();
        let stale = match self.catalog_snapshot() {
            Some(c) => now - c.at > 15_000,
            None => true,
        };
        if !stale || self.settings_ui.catalog_busy.load(Ordering::Relaxed) {
            return;
        }
        if self.settings_ui.catalog_started > 0 && now - self.settings_ui.catalog_started < 1500 {
            return;
        }
        self.settings_ui.catalog_started = now;
        self.settings_ui.catalog_busy.store(true, Ordering::Relaxed);
        let slot = self.settings_ui.catalog.clone();
        let busy = self.settings_ui.catalog_busy.clone();
        let home = config::buffdeck_home();
        let cli = config::cli_bin();
        std::thread::spawn(move || {
            let manifest = crate::cli_release::load_manifest();
            let manifest_err = manifest.as_ref().err().cloned();
            let manifest = manifest.ok();
            let installed = crate::cli_release::cached_version(
                &home.join("cli_version.json"),
                &cli,
                crate::cli_release::VERSION_CACHE_TTL_MS,
                now_ms(),
            );
            let rows = crate::checks::run_checks();
            if let Ok(mut g) = slot.lock() {
                *g = Some(Catalog {
                    installed,
                    manifest,
                    manifest_err,
                    rows,
                    at: now_ms(),
                });
            }
            busy.store(false, Ordering::Relaxed);
        });
    }

    /// Start the CLI update flow (item 23). Refuses while tabs run.
    pub(super) fn start_cli_update(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.update_busy.load(Ordering::Relaxed) {
            return;
        }
        let running = self.sessions.iter().filter(|s| s.is_some()).count().max(
            self.live
                .iter()
                .flatten()
                .filter(|l| l.session.alive())
                .count(),
        );
        if let Some(refusal) = crate::cli_release::update_refusal(running) {
            self.settings_ui.stop_and_update = true;
            self.toast(
                format!(
                    "{} ({} tab{} running)",
                    refusal,
                    running,
                    if running == 1 { "" } else { "s" }
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.settings_ui.stop_and_update = false;
        let manifest = match crate::cli_release::load_manifest() {
            Ok(m) => m,
            Err(e) => {
                self.toast(format!("CLI update: {}", e), pal().rose);
                cx.notify();
                return;
            }
        };
        self.settings_ui.update_busy.store(true, Ordering::Relaxed);
        self.settings_ui.update_seen = Some("Downloading and checking the CLI update…".into());
        if let Ok(mut g) = self.settings_ui.update_msg.lock() {
            *g = Some("Downloading and checking the CLI update…".into());
        }
        let msg = self.settings_ui.update_msg.clone();
        let busy = self.settings_ui.update_busy.clone();
        std::thread::spawn(move || {
            let text = do_cli_update(&manifest);
            if let Ok(mut g) = msg.lock() {
                *g = Some(text);
            }
            busy.store(false, Ordering::Relaxed);
        });
        cx.notify();
    }

    pub(super) fn stop_tabs_and_update(&mut self, cx: &mut Context<Self>) {
        self.close_all_chats_keep_queues(cx);
        self.start_cli_update(cx);
    }

    pub(super) fn cli_rollback(&mut self, cx: &mut Context<Self>) {
        let cli_bin = config::cli_bin();
        match crate::cli_release::rollback(&cli_bin) {
            Ok(()) => {
                let _ = std::fs::remove_file(config::buffdeck_home().join("cli_version.json"));
                self.toast("Rolled back to the previous CLI binary.", pal().lime);
            }
            Err(e) => self.toast(format!("Rollback: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// CHECKUP card (item 13): rows from the shared `checks` module, with FIX buttons.
    pub(super) fn checkup_card(&mut self, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let catalog = self.catalog_snapshot();
        let rows = catalog.as_ref().map(|c| c.rows.clone()).unwrap_or_default();
        let at = catalog.as_ref().map(|c| c.at).unwrap_or(0);
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("The same health checks as `buffdeck --doctor`. FAIL rows offer a FIX button. COPY DIAGNOSTICS copies the text with keys and tokens removed."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(
                        button_base("checkup-refresh", "REFRESH", p.cyan, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings_ui.catalog_started = 0;
                                if let Ok(mut g) = this.settings_ui.catalog.lock() {
                                    *g = None;
                                }
                                this.settings_ui.catalog_seen = 0;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button_base("checkup-copy", "COPY DIAGNOSTICS", p.cyan, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                let rows = crate::checks::run_checks();
                                let text = crate::checks::diagnostics_text(&rows);
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                                this.toast("Diagnostics copied (no keys or tokens)", pal().lime);
                            }),
                        ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.faint))
                            .child(if at > 0 {
                                format!("checked {}", fmt_ago(at))
                            } else {
                                "running checks…".to_string()
                            }),
                    ),
            );
        if rows.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("Running checks…"),
            );
        }
        for r in rows {
            let color = match r.state {
                crate::checks::CheckState::Pass => p.lime,
                crate::checks::CheckState::Fail => p.rose,
                crate::checks::CheckState::Warn => p.amber,
            };
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(if r.state == crate::checks::CheckState::Fail {
                    hxa(p.rose, 0.4)
                } else {
                    hx(p.border)
                })
                .child(pill(r.state.label(), color, 0.1, color))
                .child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.5))
                        .text_color(hx(p.text))
                        .child(r.name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(r.detail.clone()),
                );
            match &r.fix {
                crate::checks::FixKind::InstallCli => {
                    row = row.child(
                        button_base("check-fix-install", "FIX · INSTALL", p.cyan, true)
                            .on_click(cx.listener(|this, _, _, cx| this.install_cli(cx))),
                    );
                }
                crate::checks::FixKind::OpenTab(slot) => {
                    let slot = *slot;
                    row = row.child(
                        button_base(
                            format!("check-fix-tab-{}", slot),
                            "FIX · OPEN TAB",
                            p.cyan,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.spawn_session(slot, None, true, None, cx);
                        })),
                    );
                }
                crate::checks::FixKind::CopyError => {
                    let detail = r.detail.clone();
                    row = row.child(
                        button_base("check-fix-copy", "FIX · COPY ERROR", p.amber, false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                    detail.clone(),
                                ));
                                this.toast("Error copied to clipboard", pal().cyan);
                            }),
                        ),
                    );
                }
                crate::checks::FixKind::OpenConfig => {
                    row = row.child(pill("see CONFIG cards", p.muted, 0.08, p.border_hi));
                }
                crate::checks::FixKind::None => {}
            }
            body = body.child(row);
        }
        card(
            "CHECKUP",
            "health checks · PASS / FAIL with fixes",
            p.lime,
            body.into_any_element(),
        )
        .into_any_element()
    }

    /// Today's token use (all accounts, per account) and this month's credits.
    pub(crate) fn budget_usage(&self) -> (u64, [u64; MAX_PROFILES], f64) {
        let now = now_ms();
        let today = crate::util::day_key(now);
        let month: String = today.chars().take(7).collect();
        let mut total = 0u64;
        let mut per = [0u64; MAX_PROFILES];
        let mut credits = 0.0f64;
        for c in self.chats.iter() {
            if c.is_desktop() {
                continue;
            }
            let ts = if c.created_at > 0 {
                c.created_at
            } else {
                c.updated_at
            };
            let key = crate::util::day_key(ts);
            if key == today {
                total = total.saturating_add(c.prompt_tokens);
                if c.slot < MAX_PROFILES {
                    per[c.slot] = per[c.slot].saturating_add(c.prompt_tokens);
                }
            }
            if key.starts_with(&month) {
                credits += c.credits;
            }
        }
        (total, per, credits)
    }
}
