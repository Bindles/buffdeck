//! Fleet sharing, pairing, peer auto-pair, discovery polling and route updates.

use super::*;

impl AppView {
    pub fn sync_fleet_server(&mut self) {
        if self.settings.share_fleet {
            let port = self.settings.fleet_port;
            if self.fleet_server.is_none() || self.fleet_server_port != port {
                self.fleet_server = None;
                match FleetServer::start(port, Some(self.control.clone())) {
                    Ok(s) => {
                        self.fleet_server_port = port;
                        self.fleet_server = Some(s);
                        self.fleet_error = None;
                    }
                    Err(e) => {
                        bd_log!(error, "fleet", "could not start the fleet server: {}", e);
                        self.fleet_server_port = 0;
                        self.fleet_error = Some(e);
                    }
                }
            }
        } else {
            self.fleet_server = None;
            self.fleet_server_port = 0;
            self.fleet_error = None;
        }
        self.update_share_beacon();
    }

    /// Tell the LAN discovery thread what to announce (only while sharing works).
    pub fn update_share_beacon(&self) {
        let info = if self.settings.share_fleet
            && self.fleet_error.is_none()
            && self.fleet_server.is_some()
        {
            Some(ShareInfo {
                beacon_id: config::beacon_id(),
                machine_name: if self.settings.machine_name.trim().is_empty() {
                    config::hostname()
                } else {
                    self.settings.machine_name.clone()
                },
                port: self.settings.fleet_port,
            })
        } else {
            None
        };
        self.peers.set_share(info);
    }

    pub fn set_share_fleet(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.share_fleet = on;
        self.save_settings();
        self.sync_fleet_server();
        self.last_snapshot_ms = 0;
        self.last_auto_pair_ms = 0;
        if !on {
            self.clear_auto_pair();
        }
        if on {
            if let Some(err) = &self.fleet_error {
                let e = err.clone();
                self.toast(e, pal().rose);
            } else {
                let ip = config::local_ip().unwrap_or_else(|| "127.0.0.1".into());
                self.toast(
                    format!(
                        "Sharing fleet at http://{}:{}/fleet",
                        ip, self.settings.fleet_port
                    ),
                    pal().cyan,
                );
            }
        }
        cx.notify();
    }

    /// Show a fresh 6-digit pairing code on this PC (CONFIG → FLEET → PAIR PC).
    pub fn start_pairing(&mut self, cx: &mut Context<Self>) {
        let p = self.control.start_pairing();
        self.toast(
            format!(
                "Pairing code {} · valid for 5 minutes. Enter it on the other PC (CONFIG → FLEET).",
                p.code
            ),
            pal().cyan,
        );
        cx.notify();
    }

    pub fn cancel_pairing(&mut self, cx: &mut Context<Self>) {
        self.control.cancel_pairing();
        self.toast("Pairing cancelled.", pal().amber);
        cx.notify();
    }

    /// Pair with `pc` using the 6-digit code it shows. Returns true on success.
    pub fn pair_with_pc(&mut self, pc: &str, code: &str, cx: &mut Context<Self>) -> bool {
        let out = self.control.pair_with(pc, code);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            let msg = out
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("paired");
            self.toast(format!("{} — signed messages are on.", msg), pal().lime);
            self.clear_input("pairpc");
            self.clear_input("paircode");
            cx.notify();
            true
        } else {
            let err = out
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("pairing failed")
                .to_string();
            self.toast(err, pal().rose);
            cx.notify();
            false
        }
    }

    pub fn unpair_peer(&mut self, name: &str, cx: &mut Context<Self>) {
        let out = self.control.unpair_peer(name);
        if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
            // Keep auto-pair from pairing this PC again right away.
            let n = name.trim().to_string();
            if !n.is_empty()
                && !self
                    .settings
                    .removed_peers
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&n))
            {
                self.settings.removed_peers.push(n.clone());
            }
            let peer = self
                .peer_states
                .iter()
                .filter_map(|s| s.snapshot.as_ref())
                .find(|s| s.machine_name.eq_ignore_ascii_case(&n));
            if let Some(peer) = peer {
                for id in [&peer.beacon_id, &peer.machine_id] {
                    let id = id.trim();
                    if !id.is_empty() && !self.settings.removed_peers.iter().any(|x| x == id) {
                        self.settings.removed_peers.push(id.to_string());
                    }
                }
            }
            self.clear_auto_pair();
            self.save_settings();
            self.toast(
                format!(
                    "Unpaired {}. That PC can no longer send messages.",
                    name.trim()
                ),
                pal().amber,
            );
        }
        cx.notify();
    }

    /// Turn LAN auto-pair on or off (no code needed when on).
    pub fn set_auto_pair(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.auto_pair = on;
        self.save_settings();
        self.last_auto_pair_ms = 0;
        self.clear_auto_pair();
        self.toast(
            if on {
                "Auto-pair is on: BuffDeck pairs with LAN PCs automatically."
            } else {
                "Auto-pair is off: pair with a code only."
            },
            pal().cyan,
        );
        cx.notify();
    }

    pub fn set_hide_fleet_prompts(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.hide_fleet_prompts = on;
        self.save_settings();
        self.last_snapshot_ms = 0;
        self.toast(
            if on {
                "Prompts and chat titles are hidden from /fleet."
            } else {
                "Prompts and chat titles are shown in /fleet."
            },
            pal().cyan,
        );
        cx.notify();
    }

    pub fn remove_peer(&mut self, addr: &str, cx: &mut Context<Self>) {
        self.settings.peers.retain(|p| p != addr);
        // Remember it so LAN discovery does not add the same PC back later.
        if !self.settings.removed_peers.iter().any(|p| p == addr) {
            self.settings.removed_peers.push(addr.to_string());
        }
        if let Some(st) = self.peer_states.iter().find(|s| s.addr == addr)
            && let Some(snap) = &st.snapshot
        {
            for id in [&snap.beacon_id, &snap.machine_id] {
                if !id.is_empty() && !self.settings.removed_peers.iter().any(|p| p == id) {
                    self.settings.removed_peers.push(id.clone());
                }
            }
        }
        self.peers.set_peers(self.settings.peers.clone());
        self.save_settings();
        cx.notify();
    }

    pub fn live_snapshot_for(&self, slot: usize) -> Option<LiveSnapshot> {
        let live = self.live_for_exposed(slot)?;
        let chat = live.chat.as_ref();
        let mut agents: Vec<AgentBeat> = Vec::new();
        if let Some(c) = chat {
            for n in &c.agents {
                let count: u32 = n.tools.iter().map(|(_, c)| *c).sum();
                let state = if n.is_sub {
                    if n.running { "working" } else { "done" }
                } else if live.working || n.running {
                    "working"
                } else {
                    "idle"
                };
                agents.push(AgentBeat {
                    name: n.name.clone(),
                    template: n.template.clone(),
                    is_sub: n.is_sub,
                    state: state.into(),
                    steps_done: n.steps_done,
                    context_tokens: n.context_tokens,
                    tool_count: count,
                    last_tool: n.last_tool.clone(),
                    task: n.task.clone(),
                    duration_ms: n.duration_ms,
                });
            }
        }
        let last_prompt = chat
            .map(|c| c.last_prompt.clone())
            .filter(|s| !s.is_empty());
        let last_prompt_at = chat
            .map(|c| {
                if c.updated_at > 0 {
                    c.updated_at
                } else {
                    c.created_at
                }
            })
            .filter(|t| *t > 0);
        let chat_title = live
            .chat_title
            .clone()
            .or_else(|| chat.map(|c| c.title.clone()))
            .filter(|s| !s.is_empty() && s != "New chat");
        Some(LiveSnapshot {
            working: live.working,
            cwd: live.session.cwd.clone(),
            last_prompt,
            last_prompt_at,
            last_activity_at: Some(live.last_activity_at),
            context_tokens: live
                .context_tokens
                .or_else(|| chat.map(|c| c.context_tokens).filter(|t| *t > 0)),
            context_percent: live.context_percent,
            model: live.model.clone(),
            chat_id: chat.map(|c| c.chat_id.clone()),
            chat_title,
            agents,
        })
    }

    /// Add PCs found on the LAN (already verified by the discovery thread) to the peer list.
    pub(super) fn sync_discovered(&mut self, now: i64) -> bool {
        if now - self.last_discovery_ms <= 5000 {
            return false;
        }
        self.last_discovery_ms = now;
        let found = self.peers.discovered();
        let own = config::beacon_id();
        let mut added: Vec<String> = Vec::new();
        for d in found {
            if d.beacon_id == own
                || self
                    .settings
                    .removed_peers
                    .iter()
                    .any(|x| x == &d.beacon_id || x == &d.addr)
                || self.settings.peers.iter().any(|p| p == &d.addr)
            {
                continue;
            }
            // Same PC already online under another address (for example added by hand):
            // do not add a second peer entry for it.
            let d_port = d.addr.rsplit_once(':').map(|(_, p)| p.to_string());
            let already_known = self.settings.peers.iter().any(|p| {
                if p.rsplit_once(':').map(|(_, port)| port.to_string()) != d_port {
                    return false;
                }
                self.peer_states.iter().any(|st| {
                    st.addr == *p
                        && st.ok
                        && st
                            .snapshot
                            .as_ref()
                            .map(|s| {
                                s.beacon_id == d.beacon_id
                                    || (!d.machine_name.trim().is_empty()
                                        && (s.machine_name == d.machine_name
                                            || s.hostname == d.machine_name))
                            })
                            .unwrap_or(false)
                })
            });
            if already_known {
                continue;
            }
            // Same PC seen at a new address (DHCP): replace the old address.
            let old_addr = self
                .peer_states
                .iter()
                .find(|s| {
                    s.snapshot
                        .as_ref()
                        .map(|m| m.beacon_id == d.beacon_id)
                        .unwrap_or(false)
                })
                .map(|s| s.addr.clone());
            if let Some(old) = old_addr {
                self.settings.peers.retain(|p| p != &old);
            }
            self.settings.peers.push(d.addr.clone());
            let label = if d.machine_name.trim().is_empty() {
                d.addr.clone()
            } else {
                format!("{} ({})", one_line(&d.machine_name, 40), d.addr)
            };
            added.push(label);
        }
        if added.is_empty() {
            return false;
        }
        self.peers.set_peers(self.settings.peers.clone());
        self.save_settings();
        self.last_snapshot_ms = 0;
        self.toast(
            format!("Found on the LAN: {}", added.join(", ")),
            pal().cyan,
        );
        true
    }

    /// Auto-pair with online LAN peers that are not paired yet (no code).
    /// Runs the HTTP exchange on a background thread so the UI never waits.
    pub(super) fn sync_auto_pair(&mut self, now: i64) {
        if now - self.last_auto_pair_ms < 10000 {
            return;
        }
        self.last_auto_pair_ms = now;
        if !self.settings.auto_pair || !self.settings.share_fleet {
            return;
        }
        let own_beacon = config::beacon_id();
        let own_name = if self.settings.machine_name.trim().is_empty() {
            config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let own_addr = format!(
            "{}:{}",
            config::local_ip().unwrap_or_else(|| "127.0.0.1".into()),
            self.settings.fleet_port
        );
        let list = crate::peers::load_peers();
        for st in &self.peer_states {
            if !st.ok {
                continue;
            }
            let Some(snap) = &st.snapshot else { continue };
            let peer_beacon = snap.beacon_id.trim();
            if peer_beacon.is_empty() || peer_beacon == own_beacon {
                continue;
            }
            let peer_name = if !snap.machine_name.trim().is_empty() {
                snap.machine_name.trim().to_string()
            } else {
                snap.hostname.trim().to_string()
            };
            if crate::peers::find_peer(&list, &peer_name).is_some() {
                continue;
            }
            let peer_machine = snap.machine_id.trim();
            if self.settings.removed_peers.iter().any(|x| {
                x == peer_beacon
                    || x == &st.addr
                    || x.eq_ignore_ascii_case(&peer_name)
                    || (!peer_machine.is_empty() && x == peer_machine)
            }) {
                continue;
            }
            if now - self.auto_pair_try.get(&st.addr).copied().unwrap_or(0) < 10_000 {
                continue;
            }
            self.auto_pair_try.insert(st.addr.clone(), now);
            let addr = st.addr.clone();
            let msg = self.auto_pair_msg.clone();
            let own_name = own_name.clone();
            let own_beacon = own_beacon.clone();
            let own_addr = own_addr.clone();
            let peer_beacon = peer_beacon.to_string();
            std::thread::spawn(move || {
                if let Ok(true) = control::auto_pair_initiate(
                    &addr,
                    &peer_name,
                    &peer_beacon,
                    &own_name,
                    &own_beacon,
                    &own_addr,
                ) && let Ok(mut g) = msg.lock()
                {
                    g.last = Some(format!("Paired with {} on the LAN.", peer_name));
                    g.fresh = true;
                }
            });
        }
    }

    /// Give the message router the current list of local tabs and known PCs.
    pub fn update_routes(&mut self) {
        let pc_name = if self.settings.machine_name.trim().is_empty() {
            config::hostname()
        } else {
            self.settings.machine_name.clone()
        };
        let today = crate::stats::today_tokens_by_slot(&self.chats);
        let accounts: Vec<RouteAccount> = self
            .profiles
            .iter()
            .filter(|p| self.settings.account_on(p.slot) && !self.settings.account_locked(p.slot))
            .filter(|p| {
                // An account whose only live tab is incognito is left out of
                // routing and `buffdeck-msg list` completely.
                let has_incognito_live = self.incognito_tabs.slots().any(|t| {
                    tab_account(t) == p.slot && self.live.get(t).and_then(|l| l.as_ref()).is_some()
                });
                !(has_incognito_live && self.account_tab_live_exposed(p.slot).is_none())
            })
            .map(|p| {
                // Incognito tabs are never offered as live targets or folders.
                let live = self.live_for_exposed(p.slot);
                RouteAccount {
                    slot: p.slot,
                    name: p.name.clone(),
                    logged_in: p.logged_in,
                    live: live.is_some(),
                    cwd: live.map(|l| l.session.cwd.clone()).unwrap_or_default(),
                    working: live.map(|l| l.working).unwrap_or(false),
                    tokens_today: today.get(p.slot).copied().unwrap_or(0),
                }
            })
            .collect();
        // One route per PC: the same machine can show up under several addresses
        // (added by hand, found by discovery on another interface). Prefer the online
        // entry, and a LAN address over loopback.
        let mut peers: Vec<RoutePeer> = Vec::new();
        let mut peer_index: HashMap<String, usize> = HashMap::new();
        for st in &self.peer_states {
            let snap = st.snapshot.as_ref();
            let name = snap
                .map(|s| {
                    if s.machine_name.trim().is_empty() {
                        s.hostname.clone()
                    } else {
                        s.machine_name.clone()
                    }
                })
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| st.addr.clone());
            let hostname = snap.map(|s| s.hostname.clone()).unwrap_or_default();
            let accounts: Vec<RouteAccount> = snap
                .map(|s| {
                    s.accounts
                        .iter()
                        .filter(|a| a.slot < MAX_PROFILES)
                        .map(|a| RouteAccount {
                            slot: a.slot,
                            name: a.name.clone(),
                            logged_in: a.logged_in,
                            live: a.live,
                            cwd: a.cwd.clone().unwrap_or_default(),
                            working: a.status == "working",
                            tokens_today: 0,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let key = snap
                .map(|s| {
                    if !s.beacon_id.is_empty() {
                        s.beacon_id.clone()
                    } else if !s.machine_id.is_empty() {
                        s.machine_id.clone()
                    } else {
                        st.addr.clone()
                    }
                })
                .unwrap_or_else(|| st.addr.clone());
            let rp = RoutePeer {
                addr: st.addr.clone(),
                name,
                hostname,
                ok: st.ok,
                accounts,
            };
            if let Some(&i) = peer_index.get(&key) {
                let cur = &peers[i];
                let better = (rp.ok && !cur.ok)
                    || (rp.ok == cur.ok
                        && cur.addr.starts_with("127.0.0.1:")
                        && !rp.addr.starts_with("127.0.0.1:"));
                if better {
                    peers[i] = rp;
                }
                continue;
            }
            peer_index.insert(key, peers.len());
            peers.push(rp);
        }
        let sharing =
            self.settings.share_fleet && self.fleet_error.is_none() && self.fleet_server.is_some();
        let share_error = if self.settings.share_fleet {
            self.fleet_error.clone().unwrap_or_default()
        } else {
            String::new()
        };
        let routes = Routes {
            pc_name,
            hostname: config::hostname(),
            local_ip: config::local_ip().unwrap_or_default(),
            fleet_port: if sharing { self.settings.fleet_port } else { 0 },
            sharing,
            share_error,
            accounts,
            peers,
        };
        self.routes = routes.clone();
        self.routes_rev = self.routes_rev.wrapping_add(1);
        self.control.set_routes(routes);
        // A peer that is online again gets queued messages at once.
        for p in &self.routes.peers {
            if p.ok {
                self.control.wake_queued_peer(&p.name);
            }
        }
    }
}
