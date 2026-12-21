use super::{lru_evict, scroll_offset_after, visible_text};
use crate::terminal_buffer;

#[test]
fn lru_evict_respects_cap_and_skips_the_attached_shell() {
    // Under the cap: nothing to evict.
    assert_eq!(lru_evict(&[(1, 10, false), (2, 20, false)], 4), None);
    // At the cap: the least recently used unattached shell goes first.
    let tabs = [
        (1, 10, false),
        (2, 40, true),
        (3, 30, false),
        (4, 20, false),
    ];
    assert_eq!(lru_evict(&tabs, 4), Some(1));
    // The attached shell is never evicted even when it is the oldest.
    let tabs = [(1, 5, true), (2, 40, false), (3, 30, false), (4, 20, false)];
    assert_eq!(lru_evict(&tabs, 4), Some(4));
    // Ties break on the lower id.
    let tabs = [(7, 9, false), (3, 9, false), (2, 1, true)];
    assert_eq!(lru_evict(&tabs, 3), Some(3));
    // No unattached shell: spawn must refuse instead of killing the active one.
    assert_eq!(lru_evict(&[(1, 5, true)], 1), None);
}

#[test]
fn visible_text_pages_through_scrollback_and_falls_back_to_live_screen() {
    let hist: Vec<terminal_buffer::Row> = (0..10)
        .map(|i| terminal_buffer::Row::from_text(&format!("line {}", i)))
        .collect();
    // Live bottom: snapshot text.
    assert_eq!(visible_text(0, "live\n", Some(&hist), 4), "live\n");
    // 2 rows up from the bottom: rows 4..8.
    let page = visible_text(2, "live\n", Some(&hist), 4);
    assert_eq!(page, "line 4\nline 5\nline 6\nline 7\n");
    // Scroll offset beyond history clamps to the oldest page.
    let clamp = visible_text(99, "live\n", Some(&hist), 4);
    assert_eq!(clamp, "line 0\nline 1\nline 2\nline 3\n");
    // No history rows yet: live text is still copied.
    assert_eq!(visible_text(2, "live\n", Some(&[]), 4), "");
    assert_eq!(visible_text(2, "live\n", None, 4), "live\n");
}

#[test]
fn wheel_and_page_keys_move_up_into_history_with_positive_delta() {
    // Positive wheel/PageUp delta moves up into history (same as DECK).
    assert_eq!(scroll_offset_after(0, 3.0, 20), 3);
    assert_eq!(scroll_offset_after(3, 2.0, 20), 5);
    // Negative wheel/PageDown delta moves down toward the live screen.
    assert_eq!(scroll_offset_after(5, -2.0, 20), 3);
    assert_eq!(scroll_offset_after(1, -5.0, 20), 0);
    // Both ends clamp to the history length.
    assert_eq!(scroll_offset_after(19, 5.0, 20), 20);
    assert_eq!(scroll_offset_after(99, 1.0, 20), 20);
    assert_eq!(scroll_offset_after(0, -3.0, 20), 0);
    // No scrollback: the offset stays at the live screen.
    assert_eq!(scroll_offset_after(0, 4.0, 0), 0);
}
