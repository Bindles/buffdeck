//! FLEET accounts card: every Freebuff account and its projects, grouped by PC.

use super::*;
use crate::account_projects::{AccountProjectsView, short_id};
use crate::views_common::card;

fn text_line(text: impl Into<SharedString>, color: u32, size: f32) -> Div {
    div()
        .font_family(FONT_MONO)
        .text_size(px(size))
        .text_color(hx(color))
        .whitespace_normal()
        .min_w_0()
        .child(text.into())
}

impl AppView {
    /// Read-only card: which Freebuff account owns which project folder and on
    /// which PC it lives. Owners come from each PC's Freebuff Desktop state.
    pub(super) fn fleet_accounts_card(&self, view: &AccountProjectsView) -> AnyElement {
        let p = pal();
        let groups = &view.groups;
        let total_projects: usize = groups.iter().map(|g| g.projects.len()).sum();
        let mut pcs: Vec<String> = Vec::new();
        for g in groups {
            for item in &g.projects {
                let pc = if item.pc.trim().is_empty() {
                    "unknown PC".to_string()
                } else {
                    item.pc.trim().to_string()
                };
                if !pcs.iter().any(|x| x.eq_ignore_ascii_case(&pc)) {
                    pcs.push(pc);
                }
            }
        }
        let mut body = div().flex().flex_col().gap_2().w_full().min_w_0();
        body = body.child(text_line(
            format!(
                "{} Freebuff account{} · {} project{} on {} PC{}",
                groups.len(),
                if groups.len() == 1 { "" } else { "s" },
                total_projects,
                if total_projects == 1 { "" } else { "s" },
                pcs.len(),
                if pcs.len() == 1 { "" } else { "s" }
            ),
            p.muted,
            10.,
        ));
        if groups.is_empty() {
            body = body.child(text_line(
                "No Freebuff Desktop projects found yet. Open a project in Freebuff Desktop on any PC, then check back.",
                p.muted,
                10.5,
            ));
        }
        for g in groups {
            let g_pcs: Vec<String> = {
                let mut list: Vec<String> = Vec::new();
                for item in &g.projects {
                    let pc = if item.pc.trim().is_empty() {
                        "unknown PC".to_string()
                    } else {
                        item.pc.trim().to_string()
                    };
                    if !list.iter().any(|x| x.eq_ignore_ascii_case(&pc)) {
                        list.push(pc);
                    }
                }
                list
            };
            let mut head = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .min_w_0()
                .child(dot(p.cyan, true))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.))
                        .text_color(hx(p.text))
                        .min_w_0()
                        .child(g.label.clone()),
                )
                .child(pill(short_id(&g.account_id), p.muted, 0.10, p.muted))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .child(format!(
                            "{} project{} · {} PC{}",
                            g.projects.len(),
                            if g.projects.len() == 1 { "" } else { "s" },
                            g_pcs.len(),
                            if g_pcs.len() == 1 { "" } else { "s" }
                        )),
                );
            let mut block = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .min_w_0()
                .p(px(10.))
                .rounded(px(10.))
                .bg(hxa(p.bg_deep, 0.55))
                .border_1()
                .border_color(hx(p.border))
                .child(head);

            let mut last_pc = String::new();
            for item in &g.projects {
                let pc = if item.pc.trim().is_empty() {
                    "unknown PC".to_string()
                } else {
                    item.pc.trim().to_string()
                };
                if !last_pc.eq_ignore_ascii_case(&pc) {
                    last_pc = pc.clone();
                    let pc_count = g
                        .projects
                        .iter()
                        .filter(|x| {
                            let xpc = if x.pc.trim().is_empty() {
                                "unknown PC".to_string()
                            } else {
                                x.pc.trim().to_string()
                            };
                            xpc.eq_ignore_ascii_case(&pc)
                        })
                        .count();
                    head = div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .child(section_label(
                            format!(
                                "{} · {} project{}",
                                pc,
                                pc_count,
                                if pc_count == 1 { "" } else { "s" }
                            ),
                            p.violet,
                        ))
                        .child(pill(
                            if item.remote {
                                "PEER · CACHED"
                            } else {
                                "THIS PC"
                            },
                            if item.remote { p.violet } else { p.cyan },
                            0.10,
                            if item.remote { p.violet } else { p.cyan },
                        ));
                    block = block.child(div().pt(px(4.)).w_full().child(head));
                }
                block = block.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .min_w_0()
                        .pl(px(6.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(hx(p.text_soft))
                                .whitespace_nowrap()
                                .child(item.name.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.faint))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(item.path.clone()),
                        ),
                );
            }
            body = body.child(block);
        }
        body = body.child(text_line(
            "Read-only. Owners come from each PC's Freebuff Desktop state.json (accountId per project); peer rows come from cached BuffDeck workspace indexes. Account names come from local logins when known; others show a short ID.",
            p.muted,
            9.,
        ));
        card(
            "FREEBUFF ACCOUNTS · PROJECTS BY PC",
            "which account owns which folder and on which PC",
            p.cyan,
            body.into_any_element(),
        )
        .into_any_element()
    }
}
