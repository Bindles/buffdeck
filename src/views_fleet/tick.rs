//! FLEET tick: announce new remote requests and toast finished remote actions.

use super::*;

impl AppView {
    /// Announce new remote requests and toast finished remote actions (item 27).
    /// Runs from the app tick, so it works on every screen.
    pub fn fleet_tick(&mut self, cx: &mut Context<Self>) {
        let requests = self.control.pending_remote_requests();
        let ids: Vec<String> = requests.iter().map(|r| r.id.clone()).collect();
        if ids != self.fleet_ui.seen_requests {
            for r in &requests {
                if !self.fleet_ui.seen_requests.contains(&r.id) {
                    self.toast(
                        format!(
                            "{} requests remote {} on a{} — approve or deny in FLEET",
                            r.peer,
                            r.action,
                            r.slot + 1
                        ),
                        pal().amber,
                    );
                }
            }
            self.fleet_ui.seen_requests = ids;
            cx.notify();
        }
        let msg = self
            .fleet_ui
            .remote_msg
            .lock()
            .ok()
            .and_then(|mut g| g.take());
        if let Some(text) = msg {
            if let Some(rest) = text.strip_prefix("ok:") {
                self.toast(rest.to_string(), pal().cyan);
            } else {
                let body = text.strip_prefix("err:").unwrap_or(&text).to_string();
                self.toast(body, pal().rose);
            }
            cx.notify();
        }
    }
}
