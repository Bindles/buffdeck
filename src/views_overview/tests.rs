use super::{VisualLayout, VisualUi, filter_tabs, visible_tabs};
use crate::config::{MAX_CHAT_TABS, MAX_PROFILES};

#[test]
fn views_overview_pin_state_defaults_off_and_toggles() {
    let mut ui = VisualUi::default();
    assert_eq!(ui.pinned.len(), MAX_CHAT_TABS);
    assert!(ui.pinned.iter().all(|p| !p));
    ui.pinned[0] = !ui.pinned[0];
    assert!(ui.pinned[0]);
    assert!(!ui.pinned[1]);
}

#[test]
fn views_overview_filter_tabs_by_account() {
    let tabs = vec![0, 1, 2, 3, 4, 5, 6, 7];
    assert_eq!(filter_tabs(&tabs, None), tabs);
    assert_eq!(filter_tabs(&tabs, Some(0)), vec![0, 4, 5]);
    assert_eq!(filter_tabs(&tabs, Some(1)), vec![1, 6, 7]);
    assert_eq!(filter_tabs(&tabs, Some(3)), vec![3]);
    let no_three = vec![0, 1, 2, 4, 5, 6, 7];
    assert!(filter_tabs(&no_three, Some(3)).is_empty());
}

#[test]
fn views_overview_visible_tabs_puts_pinned_first() {
    let tabs = vec![0, 1, 2, 4, 6];
    let mut pinned = vec![false; MAX_CHAT_TABS];
    pinned[2] = true;
    pinned[4] = true;
    assert_eq!(visible_tabs(&tabs, None, &pinned), vec![2, 4, 0, 1, 6]);
    assert_eq!(visible_tabs(&tabs, Some(0), &pinned), vec![4, 0]);
}

#[test]
fn views_overview_layout_save_and_restore_round_trip() {
    let mut ui = VisualUi {
        account_filter: Some(1),
        ..Default::default()
    };
    ui.pinned[2] = true;
    let saved = ui.snapshot_layout();
    let json = serde_json::to_string(&saved).unwrap();
    let loaded: VisualLayout = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, saved);
    let mut restored = VisualUi::default();
    restored.apply_layout(&loaded);
    assert_eq!(restored.account_filter, Some(1));
    assert!(restored.pinned[2]);
    assert!(!restored.pinned[0]);
}

#[test]
fn views_overview_layout_normalizes_bad_values() {
    let bad = VisualLayout {
        account_filter: Some(MAX_PROFILES + 2),
        pinned: vec![true],
    };
    let fixed = bad.normalized();
    assert_eq!(fixed.account_filter, None);
    assert_eq!(fixed.pinned.len(), MAX_CHAT_TABS);
    assert!(fixed.pinned[0]);
    assert!(!fixed.pinned[1]);
}
