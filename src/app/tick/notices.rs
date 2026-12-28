//! Tick phase: watch the shared notice list and toast each new line once.
//!
//! One new line in `<live home>/notices.md` gives one quiet desktop toast:
//! the PC name and the text, for about 12 seconds. The seen byte position is
//! saved in `<live home>/notices.seen`, so a restart shows no old line again.
//! The tray stays off; a toast click waits for the tray (not added here).

use super::super::*;

impl AppView {
    pub(super) fn tick_notices(&mut self, now_ms: i64, dirty: bool) -> bool {
        if self.notice_last_scan_ms != 0 && now_ms.saturating_sub(self.notice_last_scan_ms) < 1_000
        {
            return dirty;
        }
        self.notice_last_scan_ms = now_ms;
        let home = crate::pc_status::live_home();
        let fresh = crate::notices::poll_notices(&home, &mut self.notice_watch);
        for notice in fresh {
            let title = notice.title();
            crate::notify::notify(&title, &notice.text);
            bd_log!(
                info,
                "notice",
                "toast: {} | {} | {} | {}",
                title,
                notice.kind,
                notice.text,
                notice.time
            );
        }
        dirty
    }
}
