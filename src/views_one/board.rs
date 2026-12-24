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
}
