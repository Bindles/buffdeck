//! Compact ONE navigation shared with the application title bar.
use super::*;

pub(crate) struct MachineTip(pub String);
impl Render for MachineTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        div()
            .max_w(px(480.))
            .whitespace_normal()
            .p(px(SM))
            .rounded(px(CONTROL))
            .bg(hx(p.hover))
            .text_color(hx(p.text))
            .child(self.0.clone())
    }
}
pub(crate) fn machine_label(name: &str) -> String {
    if name.chars().count() > 14 {
        format!("{}...", name.chars().take(11).collect::<String>())
    } else {
        name.to_owned()
    }
}
pub(super) fn rail_label(screen: OneScreen) -> &'static str {
    match screen {
        OneScreen::Home => "Home",
        OneScreen::Board => "Board",
        OneScreen::Team => "Team",
        OneScreen::Settings => "Settings",
        OneScreen::Agents => "Agents",
        OneScreen::Workers => "Workers",
        OneScreen::NeedsYou => "Needs you",
    }
}

pub(super) fn active(current: OneScreen, item: OneScreen) -> bool {
    current == item
}

#[cfg(test)]
mod tests {
    use super::{ONE_NAV, OneScreen, active, machine_label};
    #[test]
    fn compact_machine_and_active_rail() {
        assert_eq!(machine_label("Studio"), "Studio");
        assert_eq!(machine_label("Workshop-PC-east"), "Workshop-PC...");
        assert_eq!(
            ONE_NAV
                .iter()
                .filter(|(s, _, _)| active(OneScreen::Board, *s))
                .map(|(_, name, _)| *name)
                .collect::<Vec<_>>(),
            ["BOARD"]
        );
    }
    #[test]
    fn controls_stay_in_order() {
        let source = include_str!("../app/render/topbar.rs");
        let mut rest = source;
        for part in [
            "BUFFDECK",
            "top-one",
            "MachineTip",
            "child(status_text)",
            "top-palette",
            "night-chip",
            "render_bell_button",
            "fmt_clock",
        ] {
            rest = rest.split_once(part).unwrap().1;
        }
    }
}
