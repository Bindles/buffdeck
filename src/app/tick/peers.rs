//! Tick phase: peer health, LAN discovery and auto-pair, a2a mailbox, mail counts and snapshot.

use super::super::*;

impl AppView {
    /// Update peers, LAN discovery, a2a mail and the periodic snapshot.
    pub(super) fn tick_peers(&mut self, now: i64, cx: &mut Context<Self>, mut dirty: bool) -> bool {
        // Peers. A saved peer that was online and stops answering adds a bell
        // event (and a desktop notification when the window is not focused).
        if now - self.last_peers_copy_ms > 3000 {
            self.last_peers_copy_ms = now;
            let states = self.peers.states();
            // `last_ok_ms` moves on every peer poll. Only a visible change (online,
            // error, address) or a viewer of the "last seen" rows needs a redraw;
            // otherwise the app would redraw every ~2 s while idling.
            let changed = states.len() != self.peer_states.len()
                || states
                    .iter()
                    .zip(self.peer_states.iter())
                    .any(|(a, b)| a.ok != b.ok || a.error != b.error || a.addr != b.addr);
            let seen_changed = changed
                || states
                    .iter()
                    .zip(self.peer_states.iter())
                    .any(|(a, b)| a.last_ok_ms != b.last_ok_ms);
            let mut offline_events: Vec<(String, String)> = Vec::new();
            let mut seen: HashMap<String, bool> = HashMap::new();
            for st in &states {
                if let Some(&was) = self.peer_online.get(&st.addr)
                    && was
                    && !st.ok
                {
                    let name = st
                        .snapshot
                        .as_ref()
                        .map(|s| {
                            if s.machine_name.trim().is_empty() {
                                s.hostname.clone()
                            } else {
                                s.machine_name.clone()
                            }
                        })
                        .filter(|n| !n.trim().is_empty())
                        .unwrap_or_else(|| st.addr.clone());
                    offline_events.push((name, st.addr.clone()));
                }
                seen.insert(st.addr.clone(), st.ok);
            }
            self.peer_online = seen;
            if changed {
                self.peer_states = states;
                dirty = true;
            } else if seen_changed {
                self.peer_states = states;
                if matches!(self.nav, Nav::Fleet | Nav::Settings) {
                    dirty = true;
                }
            }
            for (name, addr) in offline_events {
                self.notify_event(
                    EventKind::PeerOffline,
                    &name,
                    &format!("Went offline ({})", addr),
                    EventTarget::fleet(),
                );
                dirty = true;
            }
        }

        // LAN discovery: add PCs that announce themselves on the network.
        if self.sync_discovered(now) {
            dirty = true;
        }

        // LAN auto-pair: pair with online LAN PCs without a code.
        self.sync_msg_target();
        self.sync_auto_pair(now);
        let ap_msg = self.auto_pair_msg.lock().ok().and_then(|mut g| {
            if g.fresh {
                g.fresh = false;
                g.last.clone()
            } else {
                None
            }
        });
        if let Some(msg) = ap_msg {
            self.toast(msg, pal().lime);
            dirty = true;
        }

        // Agent2agent mailbox: apply a background refresh or action result,
        // then refresh the file snapshot every few seconds.
        self.a2a_tick(cx, now, &mut dirty);

        // Unread mail counts for the local accounts (FLEET cards).
        if now - self.last_mail_counts_ms > 12000 {
            self.last_mail_counts_ms = now;
            let counts = crate::mail::unread_counts();
            if counts != self.mail_unread {
                self.mail_unread = counts;
                dirty = true;
            }
        }

        // Publish our own snapshot periodically.
        if now - self.last_snapshot_ms > 30000 {
            self.rebuild_snapshot();
        }

        dirty
    }
}
