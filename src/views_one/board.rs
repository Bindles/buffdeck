use super::style::{LG, SM};
use crate::board::TicketStage;

pub(super) const EMPTY: &str = "No tickets";
pub(super) fn layout(width: f32) -> (usize, f32) {
    let available = (width - 84. - 2. * LG).max(1.);
    let n = (((available + SM) / (114. + SM)).floor() as usize).clamp(1, 7);
    (n, ((available + SM) / n as f32 - SM).floor())
}
pub(super) fn edited(elapsed: Option<u64>) -> String {
    match elapsed {
        None => "—".into(),
        Some(0..60) => "now".into(),
        Some(s @ 60..3600) => format!("{}m", s / 60),
        Some(s @ 3600..86400) => format!("{}h", s / 3600),
        Some(s) => format!("{}d", s / 86400),
    }
}
pub(super) fn parts<'a>(
    title: &'a str,
    state: TicketStage,
    age: &'a str,
    id: &str,
) -> (&'a str, &'static str, &'a str, String) {
    (title, state.label(), age, format!("#{id}"))
}
/// Agent badge text shown on a ticket card. It wraps inside the card, so each
/// word must fit one line of the narrowest column.
pub(super) fn agent_badge(lane: &str, state: &str) -> String {
    format!("AGENT · {} · {}", lane.to_uppercase(), state)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seven_columns_fit() {
        for width in [1024., 1280., 1440.] {
            let (n, w) = layout(width);
            assert_eq!(n, 7);
            assert!(7. * w + 6. * SM <= width - 84. - 2. * LG);
        }
        assert_eq!(layout(640.).0, 4);
    }
    #[test]
    fn ticket_rows() {
        assert_eq!(EMPTY, "No tickets");
        assert_eq!(edited(Some(3600)), "1h");
        assert_eq!(
            parts("Map", TicketStage::Review, "1h", "2"),
            ("Map", "REVIEW", "1h", "#2".into())
        );
        assert_eq!(
            crate::board::COLUMNS.map(|s| s.label()),
            [
                "INBOX", "GRILLING", "SPEC", "TICKETS", "BUILDING", "REVIEW", "DONE"
            ]
        );
    }
    #[test]
    fn agent_badge_wraps_inside_narrow_card() {
        let text = agent_badge("Freecode lanes", "RUNNING");
        assert_eq!(text, "AGENT · FREECODE LANES · RUNNING");
        let (n, w) = layout(1118.);
        assert_eq!(n, 7);
        // MONO 11px bold is about 7px per character; card padding is 16px.
        let longest_word = text.split(' ').map(|s| s.chars().count()).max().unwrap();
        assert!(
            (longest_word * 7 + 16) as f32 <= w - 16.0,
            "word wider than card"
        );
        // One long line would clip at this width, so the badge must wrap.
        assert!((text.chars().count() * 7 + 16) as f32 > w - 16.0);
    }
}
