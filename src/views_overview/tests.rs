use super::VisualUi;
use crate::config::MAX_CHAT_TABS;

#[test]
fn views_overview_pin_state_defaults_off_and_toggles() {
    let mut ui = VisualUi::default();
    assert_eq!(ui.pinned.len(), MAX_CHAT_TABS);
    assert!(ui.pinned.iter().all(|p| !p));
    ui.pinned[0] = !ui.pinned[0];
    assert!(ui.pinned[0]);
    assert!(!ui.pinned[1]);
}
