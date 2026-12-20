use super::*;
use crate::config::{self};
use crate::log::bd_log;
use crate::peers;
use crate::util::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};

impl Control {
    /// Start (or refresh) a pairing offer on this PC: a 6-digit code with a
    /// 5-minute expiry. The other PC enters the code to pair.
    pub fn start_pairing(&self) -> peers::Pairing {
        let p = peers::new_pairing(now_ms());
        if let Ok(mut g) = self.pairing.lock() {
            *g = Some(p.clone());
        }
        p
    }

    /// The active pairing offer, or None when there is none or it expired.
    pub fn current_pairing(&self) -> Option<peers::Pairing> {
        let now = now_ms();
        let mut g = self.pairing.lock().ok()?;
        if g.as_ref().is_some_and(|p| now > p.expires_at) {
            *g = None;
        }
        g.clone()
    }

    pub fn cancel_pairing(&self) {
        if let Ok(mut g) = self.pairing.lock() {
            *g = None;
        }
    }

    /// `POST /ctl/pair-show`: start (or reuse) a pairing offer and describe it.
    pub fn handle_pair_show(&self) -> Value {
        let p = match self.current_pairing() {
            Some(p) => p,
            None => self.start_pairing(),
        };
        let expires_in_secs = ((p.expires_at - now_ms()) / 1000).max(0);
        json!({
            "ok": true,
            "pc": self.local_pc_name(),
            "code": p.code,
            "expires_in_secs": expires_in_secs,
        })
    }

    /// Local PC label used as the sender name in signed requests.
    pub fn local_pc_name(&self) -> String {
        let name = self
            .inner
            .lock()
            .map(|g| g.routes.pc_name.clone())
            .unwrap_or_default();
        if name.trim().is_empty() {
            config::hostname()
        } else {
            name.trim().to_string()
        }
    }

    /// `POST /pair/complete`: another PC enters this PC's pairing code. A wrong or
    /// expired code gets 403 and does not consume the offer; a good code derives the
    /// shared per-peer key, stores the joiner in `peers.json`, and returns the
    /// secret so the joiner derives the same key.
    pub fn handle_pair_complete(&self, body: &str) -> (u16, Value) {
        #[derive(Deserialize)]
        struct PairIn {
            #[serde(default)]
            code: String,
            #[serde(default)]
            name: String,
        }
        let Ok(i) = serde_json::from_str::<PairIn>(body) else {
            return (400, err_json("bad pairing JSON"));
        };
        let now = now_ms();
        let offer = {
            let Ok(mut g) = self.pairing.lock() else {
                return (500, err_json("state error"));
            };
            let Some(p) = g.as_ref() else {
                return (
                    403,
                    err_json("no active pairing offer on this PC (start PAIR PC first)"),
                );
            };
            if now > p.expires_at {
                *g = None;
                return (403, err_json("pairing code expired (start PAIR PC again)"));
            }
            if !peers::verify_code(p, &i.code, now) {
                return (403, err_json("wrong pairing code"));
            }
            let p = p.clone();
            *g = None;
            p
        };
        let peer_name: String = {
            let n = i.name.trim();
            if n.is_empty() {
                "peer".to_string()
            } else {
                n.chars().take(40).collect()
            }
        };
        let key = peers::derive_key(&offer.secret, &offer.code);
        let mut list = peers::load_peers();
        peers::upsert_peer(
            &mut list,
            peers::Peer {
                name: peer_name.clone(),
                key_hex: peers::key_to_hex(&key),
                trust: peers::TrustLevel::Agent,
                paired_at: now,
                ..Default::default()
            },
        );
        if let Err(e) = peers::save_peers(&list) {
            return (500, err_json(&format!("could not save peers.json: {}", e)));
        }
        bd_log!(info, "control", "paired with {}", peer_name);
        (
            200,
            json!({
                "ok": true,
                "name": self.local_pc_name(),
                "peer": peer_name,
                "secret": peers::key_to_hex(&offer.secret),
            }),
        )
    }

    /// Local fleet address (LAN IP and fleet port) for auto-pair requests.
    fn local_addr(&self, settings: &config::Settings) -> String {
        let ip = config::local_ip().unwrap_or_else(|| "127.0.0.1".into());
        format!("{}:{}", ip, settings.fleet_port)
    }

    /// `POST /pair/auto`: a BuffDeck PC on the LAN asks to pair without a code.
    /// The sender must prove it is the BuffDeck instance at `addr` (its `/fleet`
    /// snapshot carries the same beacon id) and the TCP source must match that
    /// address. With `key_hex` the sender offers a fresh 256-bit key; without it
    /// the sender asks this PC to start the exchange (lower beacon id starts).
    pub fn handle_pair_auto(&self, body: &str, remote_ip: &str) -> (u16, Value) {
        #[derive(Deserialize)]
        struct AutoIn {
            #[serde(default)]
            name: String,
            #[serde(default)]
            beacon_id: String,
            #[serde(default)]
            addr: String,
            #[serde(default)]
            key_hex: String,
        }
        let Ok(i) = serde_json::from_str::<AutoIn>(body) else {
            return (400, err_json("bad auto-pair JSON"));
        };
        let settings = config::load_settings();
        if !settings.auto_pair {
            return (403, err_json("auto-pair is off on this PC"));
        }
        let beacon = i.beacon_id.trim();
        if beacon.is_empty() || beacon.len() > 128 {
            return (400, err_json("bad beacon id"));
        }
        let addr = i.addr.trim();
        let Some((host, _port)) = addr.rsplit_once(':') else {
            return (400, err_json("bad address"));
        };
        if host != remote_ip {
            return (403, err_json("address does not match the sender"));
        }
        let own_beacon = config::beacon_id();
        if beacon == own_beacon {
            return (400, err_json("cannot pair with this PC"));
        }
        // Verify the sender: its /fleet snapshot must report the same beacon id.
        let Ok(snap) = crate::fleet::fetch_snapshot(addr) else {
            return (403, err_json("could not verify the sender"));
        };
        if snap.beacon_id != beacon {
            return (403, err_json("sender beacon id does not match"));
        }
        let peer_name: String = {
            let n = if !snap.machine_name.trim().is_empty() {
                snap.machine_name.trim()
            } else if !i.name.trim().is_empty() {
                i.name.trim()
            } else {
                "peer"
            };
            n.chars().take(40).collect()
        };
        let peer_machine = snap.machine_id.trim();
        if settings.removed_peers.iter().any(|x| {
            x == beacon
                || x == addr
                || x.eq_ignore_ascii_case(&peer_name)
                || (!peer_machine.is_empty() && x == peer_machine)
        }) {
            return (403, err_json("this PC was removed on this PC"));
        }
        let key_hex = i.key_hex.trim();
        if key_hex.is_empty() {
            // Pair request: only the PC with the lower beacon id starts the key exchange.
            if own_beacon.as_str() >= beacon {
                return (200, json!({"ok": true, "ignored": true}));
            }
            let mut list = peers::load_peers();
            let existing = peers::find_peer(&list, &peer_name).cloned();
            if let Some(existing) = &existing
                && !existing.auto
            {
                return (403, err_json("already paired by hand"));
            }
            let key_hex = match &existing {
                Some(e) => e.key_hex.clone(),
                None => {
                    let key_hex = peers::key_to_hex(&peers::random_key());
                    peers::upsert_peer(
                        &mut list,
                        peers::Peer {
                            name: peer_name.clone(),
                            key_hex: key_hex.clone(),
                            trust: peers::TrustLevel::Agent,
                            paired_at: now_ms(),
                            auto: true,
                            beacon_id: beacon.to_string(),
                        },
                    );
                    if let Err(e) = peers::save_peers(&list) {
                        return (500, err_json(&format!("could not save peers.json: {}", e)));
                    }
                    key_hex
                }
            };
            let body = json!({
                "name": self.local_pc_name(),
                "beacon_id": own_beacon,
                "addr": self.local_addr(&settings),
                "key_hex": key_hex,
            })
            .to_string();
            let url = format!("http://{}/pair/auto", addr);
            match post_json_plain(&url, &body, 3000) {
                Ok((200, _)) => {
                    bd_log!(info, "control", "auto-paired with {}", peer_name);
                    (200, json!({"ok": true, "name": self.local_pc_name()}))
                }
                Ok((st, _)) => (
                    502,
                    err_json(&format!("sender refused the key (HTTP {})", st)),
                ),
                Err(e) => (502, err_json(&format!("could not send the key: {}", e))),
            }
        } else {
            let Some(key) = peers::key_from_hex(key_hex) else {
                return (400, err_json("bad key"));
            };
            let mut list = peers::load_peers();
            if let Some(existing) = peers::find_peer(&list, &peer_name)
                && !existing.auto
            {
                return (403, err_json("already paired by hand"));
            }
            peers::upsert_peer(
                &mut list,
                peers::Peer {
                    name: peer_name.clone(),
                    key_hex: peers::key_to_hex(&key),
                    trust: peers::TrustLevel::Agent,
                    paired_at: now_ms(),
                    auto: true,
                    beacon_id: beacon.to_string(),
                },
            );
            if let Err(e) = peers::save_peers(&list) {
                return (500, err_json(&format!("could not save peers.json: {}", e)));
            }
            bd_log!(info, "control", "auto-paired with {}", peer_name);
            (200, json!({"ok": true, "name": self.local_pc_name()}))
        }
    }

    /// Pair with another PC by entering the code it shows (CONFIG → FLEET or
    /// `buffdeck-msg pair <pc> <code>`).
    pub fn pair_with(&self, pc: &str, code: &str) -> Value {
        let pc = pc.trim();
        let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
        if pc.is_empty() || code.len() != 6 {
            return err_json("enter a PC name and its 6-digit pairing code");
        }
        let addr = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            let Some(peer) = g
                .routes
                .peers
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(pc))
            else {
                return err_json(&format!(
                    "unknown PC {}: add it to PEERS or turn on SHARE ON LAN on both PCs first",
                    pc
                ));
            };
            peer.addr.clone()
        };
        let local = self.local_pc_name();
        let body = json!({"code": code, "name": local}).to_string();
        let url = format!("http://{}/pair/complete", addr);
        match post_json_plain(&url, &body, 3000) {
            Ok((200, resp)) => {
                let Ok(v) = serde_json::from_str::<Value>(&resp) else {
                    return err_json("bad pairing response from the other PC");
                };
                let Some(secret) = v
                    .get("secret")
                    .and_then(|s| s.as_str())
                    .and_then(peers::key_from_hex)
                else {
                    return err_json("bad pairing response: missing key secret");
                };
                let peer_name = v
                    .get("name")
                    .and_then(|s| s.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| pc.to_string());
                let key = peers::derive_key(&secret, &code);
                let mut list = peers::load_peers();
                peers::upsert_peer(
                    &mut list,
                    peers::Peer {
                        name: peer_name.clone(),
                        key_hex: peers::key_to_hex(&key),
                        trust: peers::TrustLevel::Agent,
                        paired_at: now_ms(),
                        ..Default::default()
                    },
                );
                match peers::save_peers(&list) {
                    Ok(()) => {
                        bd_log!(info, "control", "paired with {} ({})", peer_name, pc);
                        json!({
                            "ok": true,
                            "peer": peer_name,
                            "message": format!("paired with {}", peer_name),
                        })
                    }
                    Err(e) => err_json(&format!("could not save peers.json: {}", e)),
                }
            }
            Ok((status, resp)) => {
                let msg = serde_json::from_str::<Value>(&resp)
                    .ok()
                    .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
                    .unwrap_or_else(|| format!("PC {} refused pairing (HTTP {})", pc, status));
                err_json(&msg)
            }
            Err(e) => err_json(&format!("could not reach {} ({}): {}", pc, addr, e)),
        }
    }

    /// Remove a paired peer from `peers.json`.
    pub fn unpair_peer(&self, name: &str) -> Value {
        let mut list = peers::load_peers();
        let removed = peers::remove_peer(&mut list, name);
        if removed && let Err(e) = peers::save_peers(&list) {
            return err_json(&format!("could not save peers.json: {}", e));
        }
        if removed {
            bd_log!(info, "control", "unpaired {}", name.trim());
        }
        json!({"ok": true, "removed": removed})
    }
}

/// Auto-pair with a LAN peer without a code. The PC with the lower beacon id
/// offers a fresh 256-bit key; the other PC asks it to start. The receiver
/// verifies the sender through its `/fleet` snapshot before it stores the key.
/// Returns Ok(true) when this PC stored the peer, Ok(false) when it only asked
/// the other PC to start.
pub fn auto_pair_initiate(
    addr: &str,
    peer_name: &str,
    peer_beacon: &str,
    own_name: &str,
    own_beacon: &str,
    own_addr: &str,
) -> Result<bool, String> {
    let lower = own_beacon < peer_beacon;
    let key_hex = if lower {
        peers::key_to_hex(&peers::random_key())
    } else {
        String::new()
    };
    let body = json!({
        "name": own_name,
        "beacon_id": own_beacon,
        "addr": own_addr,
        "key_hex": key_hex,
    })
    .to_string();
    let url = format!("http://{}/pair/auto", addr.trim());
    let (status, resp) = post_json_plain(&url, &body, 3000)?;
    if status != 200 {
        let msg = serde_json::from_str::<Value>(&resp)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
            .unwrap_or_else(|| format!("peer returned HTTP {}", status));
        return Err(msg);
    }
    if !lower {
        return Ok(false);
    }
    let name = serde_json::from_str::<Value>(&resp)
        .ok()
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(String::from))
        .map(|s| s.trim().chars().take(40).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| peer_name.trim().chars().take(40).collect());
    let mut list = peers::load_peers();
    peers::upsert_peer(
        &mut list,
        peers::Peer {
            name: name.clone(),
            key_hex,
            trust: peers::TrustLevel::Agent,
            paired_at: now_ms(),
            auto: true,
            beacon_id: peer_beacon.to_string(),
        },
    );
    peers::save_peers(&list)?;
    bd_log!(info, "control", "auto-paired with {}", name);
    Ok(true)
}

/// Move an old shared `msg_key` from settings into `peers.json` as the paired peer
/// `legacy` (one time), then clear it from settings. Returns true when settings
/// changed and should be saved. No key material is logged.
pub fn migrate_legacy_msg_key(settings: &mut config::Settings) -> bool {
    let key = settings.msg_key.trim().to_string();
    if key.is_empty() {
        return false;
    }
    let mut list = peers::load_peers();
    if peers::find_peer(&list, "legacy").is_none() {
        peers::upsert_peer(
            &mut list,
            peers::Peer {
                name: "legacy".into(),
                key_hex: peers::key_to_hex(&peers::legacy_key(&key)),
                trust: peers::TrustLevel::Agent,
                paired_at: now_ms(),
                ..Default::default()
            },
        );
        if let Err(e) = peers::save_peers(&list) {
            bd_log!(
                error,
                "control",
                "could not save the migrated message key: {}",
                e
            );
            return false;
        }
    }
    settings.msg_key.clear();
    bd_log!(
        info,
        "control",
        "migrated the old message key to the paired peer legacy"
    );
    true
}
