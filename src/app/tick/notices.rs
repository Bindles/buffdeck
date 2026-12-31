//! Tick phase: watch the shared notice list and toast each new line once.
//!
//! One new line in `<live home>/notices.md` gives one quiet toast: the PC
//! name and the text. The seen byte position is saved in
//! `<live home>/notices.seen`, so a restart shows no old line again.
//! `Settings.notice_toast` picks the path: the default `drawn` card stack in
//! this hidden app, or the old `native` Windows toast. Only one path runs.
//! The tray stays off; a toast click waits for the tray (not added here).

use super::super::*;

impl AppView {
    pub(super) fn tick_notices(
        &mut self,
        now_ms: i64,
        cx: &mut Context<Self>,
        dirty: bool,
    ) -> bool {
        if self.notice_last_scan_ms != 0 && now_ms.saturating_sub(self.notice_last_scan_ms) < 5_000
        {
            return dirty;
        }
        self.notice_last_scan_ms = now_ms;
        let home = crate::pc_status::live_home();
        let fresh = crate::notices::poll_notices(&home, &mut self.notice_watch);
        if fresh.is_empty() {
            return dirty;
        }
        match self.settings.notice_toast {
            crate::notices::NoticeToastPath::Drawn => {
                let reduce_motion = self.settings.reduce_motion;
                self.notice_toast.update(cx, |toast, cx| {
                    toast.set_reduce_motion(reduce_motion);
                    toast.push(fresh, cx);
                });
            }
            crate::notices::NoticeToastPath::Native => {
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
            }
        }
        dirty
    }
}
