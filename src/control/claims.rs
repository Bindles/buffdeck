use super::*;
use crate::config::{self, MAX_PROFILES};
use crate::peers;
use crate::util::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

impl Control {
    /// Pause task dispatch to `slot` until `until_ms` (0 clears the pause).
    pub fn set_quota_paused(&self, slot: usize, until_ms: i64) {
        if let Ok(mut g) = self.inner.lock()
            && slot < MAX_PROFILES
        {
            g.quota_paused_until[slot] = until_ms;
        }
    }

    /// The local retry deadline is separate from a provider quota reset.
    pub fn quota_retry_at(&self, slot: usize, now: i64) -> Option<i64> {
        self.inner
            .lock()
            .ok()?
            .quota_paused_until
            .get(slot)
            .copied()
            .filter(|t| *t > now)
    }

    /// True while `slot` is in a worker quota pause at `now`.
    pub fn quota_paused(&self, slot: usize, now: i64) -> bool {
        self.inner
            .lock()
            .map(|g| slot < MAX_PROFILES && g.quota_paused_until[slot] > now)
            .unwrap_or(false)
    }

    /// `POST /ctl/claim`: claim a file path with expiry so two agents do not
    /// edit the same file. `owner` defaults to this PC/account label.
    #[cfg(test)]
    pub fn handle_claim(
        &self,
        path: &str,
        owner: Option<&str>,
        note: &str,
        ttl_ms: Option<u64>,
    ) -> Value {
        self.handle_claim_from(path, owner, note, ttl_ms, None)
    }

    /// Like [`Self::handle_claim`], with the caller's slot. When a slot is set,
    /// the owner label is derived from it and a client-supplied owner is ignored.
    /// Active claims from paired PCs block the same path for other owners.
    pub fn handle_claim_from(
        &self,
        path: &str,
        owner: Option<&str>,
        note: &str,
        ttl_ms: Option<u64>,
        from_slot: Option<usize>,
    ) -> Value {
        let owner = if from_slot.is_some() {
            self.local_actor_label(from_slot)
        } else {
            owner
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.local_actor_label(None))
        };
        let ttl = ttl_ms
            .unwrap_or(crate::claims::DEFAULT_CLAIM_TTL_MS as u64)
            .clamp(1_000, crate::claims::MAX_CLAIM_TTL_MS as u64) as i64;
        // Pull peer bus events first so an offline/restart peer's claim is known,
        // then rebuild from the local bus in case the app restarted.
        let _ = self.handle_bus_pull(None);
        self.replay_remote_claims();
        self.claims_replayed.store(true, Ordering::Release);
        let now = now_ms();
        let remote: Vec<crate::claims::Claim> = self
            .inner
            .lock()
            .map(|g| {
                g.remote_claims
                    .iter()
                    .filter(|c| c.until_ms > now)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        match crate::claims::claim_checked(path, &owner, note, now, ttl, &remote) {
            Ok(claim) => {
                self.mirror_bus(
                    "claims",
                    &json!({
                        "path": claim.path,
                        "owner": claim.owner,
                        "until_ms": claim.until_ms
                    })
                    .to_string(),
                );
                json!({"ok": true, "claim": claim})
            }
            Err(e) => {
                let mut out = err_json(&e);
                if e.contains("another PC") {
                    out["conflict"] = json!("remote");
                }
                out
            }
        }
    }

    /// `POST /ctl/claim-release`: release a claim held by `owner` (default label).
    #[cfg(test)]
    pub fn handle_claim_release(&self, path: &str, owner: Option<&str>) -> Value {
        self.handle_claim_release_from(path, owner, None)
    }

    /// Like [`Self::handle_claim_release`], with the caller's slot (owner from
    /// slot when set). Mirrors the release on the bus so other PCs can drop it.
    pub fn handle_claim_release_from(
        &self,
        path: &str,
        owner: Option<&str>,
        from_slot: Option<usize>,
    ) -> Value {
        let owner = if from_slot.is_some() {
            self.local_actor_label(from_slot)
        } else {
            owner
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.local_actor_label(None))
        };
        let released = crate::claims::release(path, &owner, now_ms());
        if released {
            self.mirror_bus(
                "claims",
                &json!({
                    "path": crate::claims::clean_path(path),
                    "owner": owner,
                    "until_ms": 0
                })
                .to_string(),
            );
        }
        json!({"ok": true, "released": released, "owner": owner})
    }

    /// Remember (or drop) a claim mirror from a paired PC (bus topic `claims`).
    /// The owner label must belong to the authenticated peer, and the expiry is
    /// clamped so a peer cannot pin a path forever.
    pub(super) fn record_remote_claim(&self, peer: &str, text: &str, now: i64) {
        #[derive(Deserialize)]
        struct ClaimIn {
            #[serde(default)]
            path: String,
            #[serde(default)]
            owner: String,
            #[serde(default)]
            until_ms: i64,
        }
        let Ok(c) = serde_json::from_str::<ClaimIn>(text) else {
            return;
        };
        let path = crate::claims::clean_path(&c.path);
        let owner: String = c.owner.trim().chars().take(80).collect();
        if path.is_empty()
            || owner.is_empty()
            || !crate::xpc::lease_owner_matches_peer(peer, &owner)
        {
            return;
        }
        let max_until =
            now.saturating_add(crate::claims::MAX_CLAIM_TTL_MS + crate::xpc::REMOTE_LEASE_SKEW_MS);
        let until_ms = c.until_ms.clamp(0, max_until);
        if let Ok(mut g) = self.inner.lock() {
            g.remote_claims.retain(|x| {
                x.until_ms > now && !(x.path == path && x.owner.eq_ignore_ascii_case(&owner))
            });
            if until_ms > now {
                g.remote_claims.push(crate::claims::Claim {
                    path,
                    owner,
                    note: String::new(),
                    since_ms: now,
                    until_ms,
                });
            }
            // Redraw the autonomy card on the next app tick.
            g.touch();
        }
    }

    /// Rebuild remote claim mirrors from `claims` events on the local bus,
    /// accepting only events whose sender prefix is a paired PC with agent
    /// (or control) trust. Bus order keeps a later release over a claim.
    fn replay_remote_claims(&self) {
        let list = peers::load_peers();
        if list.is_empty() {
            return;
        }
        let now = now_ms();
        for ev in crate::bus::events() {
            if ev.topic != "claims" {
                continue;
            }
            let Some((peer, _)) = ev.from.split_once('/') else {
                continue;
            };
            let peer = peer.trim();
            let Some(p) = list.iter().find(|p| p.name.eq_ignore_ascii_case(peer)) else {
                continue;
            };
            if !p.trust.allows_chat() {
                continue;
            }
            self.record_remote_claim(peer, &ev.text, now);
        }
    }

    fn replay_remote_claims_once(&self) {
        if self.claims_replayed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.replay_remote_claims();
    }

    /// Active file claims from this PC plus mirrored claims from paired PCs,
    /// sorted by path (the board and `buffdeck-msg claims` share this list).
    pub fn active_claims(&self, now: i64) -> Vec<crate::claims::Claim> {
        self.replay_remote_claims_once();
        let mut out = crate::claims::active(now);
        if let Ok(g) = self.inner.lock() {
            for c in &g.remote_claims {
                if c.until_ms > now
                    && !out
                        .iter()
                        .any(|x| x.path == c.path && x.owner.eq_ignore_ascii_case(&c.owner))
                {
                    out.push(c.clone());
                }
            }
        }
        out.sort_by(|a, b| {
            a.path.cmp(&b.path).then_with(|| {
                a.owner
                    .to_ascii_lowercase()
                    .cmp(&b.owner.to_ascii_lowercase())
            })
        });
        out
    }

    /// `POST /ctl/claims`: active file claims, sorted by path. Pulls peer bus
    /// events and rebuilds remote mirrors from the local bus first.
    pub fn handle_claims(&self) -> Value {
        let _ = self.handle_bus_pull(None);
        self.replay_remote_claims();
        self.claims_replayed.store(true, Ordering::Release);
        let claims = self.active_claims(now_ms());
        json!({"ok": true, "claims": claims})
    }

    /// Local sender label `{pc_name}/{aN|user}` for memory and task records.
    pub(super) fn local_actor_label(&self, from_slot: Option<usize>) -> String {
        let name = self
            .inner
            .lock()
            .map(|g| g.routes.pc_name.clone())
            .unwrap_or_default();
        // The control server can answer before the app pushes its route table
        // (routes.pc_name is still empty). Use the saved machine name in that
        // window so the owner label never flips mid-lease.
        let local_name = if name.trim().is_empty() {
            let saved = config::load_settings().machine_name;
            if saved.trim().is_empty() {
                config::hostname()
            } else {
                saved.trim().to_string()
            }
        } else {
            name.trim().to_string()
        };
        let from_tail = from_slot
            .map(crate::mail::slot_tag)
            .unwrap_or_else(|| "user".into());
        format!("{}/{}", local_name, from_tail)
    }

    /// `POST /ctl/memory-add`: append one note to the shared memory log.
    pub fn handle_memory_add(
        &self,
        kind: &str,
        project: &str,
        text: &str,
        from_slot: Option<usize>,
    ) -> Value {
        let label = self.local_actor_label(from_slot);
        let text = redact_secrets(text);
        match crate::memory::add(kind, project, &label, &text, now_ms()) {
            Ok(note) => {
                self.mirror_bus(
                    "memory",
                    &Self::mirror_line(&[
                        &format!("memory {} {}", note.kind, note.id),
                        &note.project,
                        &note.text,
                    ]),
                );
                json!({"ok": true, "note": note})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/memory-rm`: delete one note by id.
    pub fn handle_memory_remove(&self, id: &str) -> Value {
        match crate::memory::remove(id) {
            Ok(note) => {
                self.mirror_bus(
                    "memory",
                    &Self::mirror_line(&[
                        &format!("memory removed {}", note.id),
                        &note.project,
                        &note.text,
                    ]),
                );
                json!({"ok": true, "id": note.id})
            }
            Err(e) => err_json(&e),
        }
    }

    /// `POST /ctl/memory-prune`: keep the newest `keep` notes of `kind` (or all
    /// notes when `kind` is empty) and delete the rest.
    pub fn handle_memory_prune(&self, kind: Option<&str>, keep: usize) -> Value {
        let removed = crate::memory::prune(kind, keep);
        if removed > 0 {
            self.mirror_bus(
                "memory",
                &Self::mirror_line(&[
                    &format!("memory pruned {} old note(s)", removed),
                    kind.unwrap_or("all"),
                    &format!("kept newest {}", keep.max(1)),
                ]),
            );
        }
        json!({"ok": true, "removed": removed})
    }

    /// `POST /ctl/memory-read`: notes newest last, optional project/kind filter.
    pub fn handle_memory_read(
        &self,
        project: Option<&str>,
        kind: Option<&str>,
        limit: usize,
    ) -> Value {
        let notes = crate::memory::notes(project, kind, limit);
        json!({"ok": true, "notes": notes})
    }

    /// `POST /ctl/memory-search`: notes matching a substring query.
    pub fn handle_memory_search(&self, query: &str, project: Option<&str>, limit: usize) -> Value {
        let notes = crate::memory::search(query, project, limit);
        json!({"ok": true, "notes": notes})
    }
}
