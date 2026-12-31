use super::style::{LG, SM};

pub(super) const EMPTY: &str = "No tickets";
pub(super) fn layout(width: f32) -> (usize, f32) {
    let available = (width - 84. - 2. * LG).max(1.);
    // Prefer balanced rows of 4 + 3 on a medium window to a single orphan.
    let fit = (((available + SM) / (114. + SM)).floor() as usize).clamp(1, 7);
    let n = if fit == 7 { 7 } else { fit.min(4) };
    (n, ((available + SM) / n as f32 - SM).floor())
}
pub(super) fn edited(elapsed: Option<u64>) -> String {
    match elapsed {
        None => "unknown".into(),
        Some(0..60) => "now".into(),
        Some(s @ 60..3600) => format!("{}m", s / 60),
        Some(s @ 3600..86400) => format!("{}h", s / 3600),
        Some(s) => format!("{}d", s / 86400),
    }
}
/// Local UI wording only. The control door still receives the original label.
pub(super) fn action(label: &str) -> String {
    match label {
        "WATCH BUILDING" => "View progress".into(),
        "APPROVE SPEC" => "Approve plan".into(),
        _ => super::state_label(label),
    }
}

/// A short name keeps lane and status on separate, predictable lines.
pub(super) fn lane_label(name: &str) -> &str {
    match name {
        "Freebuff chats" => "Freebuff",
        "Freecode lanes" => "Freecode",
        "Local CLIs" => "Local tools",
        "Flock jobs" => "Flock",
        _ => name,
    }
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
        assert_eq!(edited(None), "unknown");
        assert_eq!(
            crate::board::COLUMNS.map(|s| s.label()),
            [
                "INBOX", "GRILLING", "SPEC", "TICKETS", "BUILDING", "REVIEW", "DONE"
            ]
        );
    }
    #[test]
    fn ticket_labels_keep_state_and_lane_distinct() {
        assert_eq!(action("WATCH BUILDING"), "View progress");
        assert_eq!(super::super::state_label("RUNNING"), "Running");
        assert_eq!(lane_label("Freecode lanes"), "Freecode");
        assert_eq!(lane_label("New lane"), "New lane");
    }
    #[test]
    fn columns_stay_inside_the_page_during_resize() {
        for viewport in 320..=2048 {
            let available = viewport as f32 - 84. - 2. * LG;
            let (n, w) = layout(viewport as f32);
            assert!(matches!(n, 1..=4 | 7));
            assert!(w >= 114.);
            let used = n as f32 * (w + SM) - SM;
            assert!(used <= available && used > available - n as f32);
        }
    }
}
