use super::*;
use crate::config::{self};
use crate::log::bd_log;
use crate::peers;
use crate::util::now_ms;
use serde_json::{Value, json};

impl Control {
    /// `POST /ctl/mail-send`: passive mail to local accounts and/or paired PCs.
    /// It never starts a chat or types a prompt; the target reads it with
    /// `buffdeck-msg mail read` during its own turn.
    pub fn handle_mail_send(&self, to_raw: &str, text: &str, from_slot: Option<usize>) -> Value {
        let text = redact_secrets(&truncate_chars(
            &collapse_text(text),
            crate::mail::MAX_MAIL_CHARS,
        ));
        if text.is_empty() {
            return err_json("missing mail text");
        }
        let targets: Vec<String> = to_raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if targets.is_empty() {
            return err_json("missing target (a1..a4 or <pc>/aN)");
        }
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let from_tail = from_slot
            .map(crate::mail::slot_tag)
            .unwrap_or_else(|| "user".into());
        let from_label = format!("{}/{}", local_name, from_tail);
        let settings = config::load_settings();
        let mut sent: Vec<Value> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for t in &targets {
            if let Some((pc, acct)) = t.split_once('/') {
                let pc = pc.trim();
                let acct = acct.trim();
                let Some(peer) = routes.peers.iter().find(|p| {
                    p.name.eq_ignore_ascii_case(pc) || p.hostname.eq_ignore_ascii_case(pc)
                }) else {
                    errors.push(format!(
                        "unknown PC {} (add it to PEERS or turn on SHARE ON LAN)",
                        pc
                    ));
                    continue;
                };
                let Some(slot) = crate::mail::parse_slot(acct).or_else(|| {
                    peer.accounts
                        .iter()
                        .find(|a| a.name.eq_ignore_ascii_case(acct))
                        .map(|a| a.slot)
                }) else {
                    errors.push(format!("{} has no account {}", pc, acct));
                    continue;
                };
                let body = json!({
                    "from": from_tail,
                    "slot": slot,
                    "text": text,
                })
                .to_string();
                let url = format!("http://{}/mail", peer.addr);
                match signed_post_json(&url, &body, 4000, &peer.name, &local_name) {
                    Ok(_) => sent.push(json!({"to": t, "ok": true})),
                    Err(e) => errors.push(format!("{}: {}", t, e)),
                }
            } else {
                let slot = crate::mail::parse_slot(t).or_else(|| {
                    routes
                        .accounts
                        .iter()
                        .find(|a| a.name.eq_ignore_ascii_case(t))
                        .map(|a| a.slot)
                });
                let Some(slot) = slot else {
                    errors.push(format!("unknown target {} (use a1..a4 or <pc>/aN)", t));
                    continue;
                };
                let logged_in = routes
                    .accounts
                    .iter()
                    .find(|a| a.slot == slot)
                    .is_some_and(|a| a.logged_in);
                if !logged_in {
                    errors.push(format!("a{} is not logged in", slot + 1));
                    continue;
                }
                if !settings.account_on(slot) || settings.account_locked(slot) {
                    errors.push(format!("a{} is off or locked", slot + 1));
                    continue;
                }
                match crate::mail::deliver(&from_label, slot, &text, now_ms()) {
                    Ok(m) => sent.push(json!({"to": t, "ok": true, "id": m.id})),
                    Err(e) => errors.push(format!("{}: {}", t, e)),
                }
            }
        }
        if sent.is_empty() {
            return err_json(&errors.join("; "));
        }
        json!({"ok": true, "sent": sent, "errors": errors})
    }

    /// `POST /ctl/mail-read`: unread mail for one slot (or all slots). Marks it
    /// read unless `peek` is true.
    pub fn handle_mail_read(&self, slot: Option<usize>, peek: bool) -> Value {
        let list = crate::mail::unread(slot);
        let ids: Vec<String> = list.iter().map(|m| m.id.clone()).collect();
        if !peek && !ids.is_empty() {
            crate::mail::mark_read(&ids, now_ms());
        }
        json!({"ok": true, "messages": list, "count": list.len()})
    }

    /// `POST /ctl/mail-status`: unread mail count per slot.
    pub fn handle_mail_status(&self) -> Value {
        let counts = crate::mail::unread_counts();
        let slots: Vec<Value> = counts
            .iter()
            .enumerate()
            .map(|(s, n)| json!({"slot": s, "tag": crate::mail::slot_tag(s), "unread": n}))
            .collect();
        let total: usize = counts.iter().sum();
        json!({"ok": true, "slots": slots, "total": total})
    }

    /// `POST /ctl/bus-post`: append one event to the shared bus and push it to
    /// paired PCs (best effort). No chat start, no prompt, no LLM call.
    #[cfg(test)]
    pub fn handle_bus_post(&self, topic: &str, text: &str, from_slot: Option<usize>) -> Value {
        self.handle_bus_post_from(topic, text, from_slot, None)
    }

    /// `POST /ctl/bus-post` with an optional provider alias (`from_agent`).
    /// Provider tabs set `BUFFDECK_AGENT`, so notes show `pc/kilo` instead of
    /// a Freebuff-only slot tag. Invalid aliases are refused.
    pub fn handle_bus_post_from(
        &self,
        topic: &str,
        text: &str,
        from_slot: Option<usize>,
        from_agent: Option<&str>,
    ) -> Value {
        let text = redact_secrets(text);
        let pc_name = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            g.routes.pc_name.clone()
        };
        let local_name = if pc_name.trim().is_empty() {
            config::hostname()
        } else {
            pc_name.trim().to_string()
        };
        let from_tail = match from_agent.map(str::trim).filter(|a| !a.is_empty()) {
            Some(raw) => match crate::agent_mesh::clean_sender(raw) {
                Ok(a) => a,
                Err(e) => return err_json(&e),
            },
            None => from_slot
                .map(crate::mail::slot_tag)
                .unwrap_or_else(|| "user".into()),
        };
        let from_label = format!("{}/{}", local_name, from_tail);
        let at = now_ms();
        let ev = match crate::bus::append("", topic, &from_label, &text, at) {
            Ok(ev) => ev,
            Err(e) => return err_json(&e),
        };
        // Push to paired peers (best effort; a failure does not undo the post).
        let (pushed, errors) = self.push_bus_event(&ev, &from_tail);
        json!({"ok": true, "event": ev, "pushed": pushed, "errors": errors})
    }

    /// Push one bus event to every currently paired PC over signed `/bus`.
    /// Best effort: returns pushed peer names and per-peer error strings.
    fn push_bus_event(
        &self,
        ev: &crate::bus::BusEvent,
        from_tail: &str,
    ) -> (Vec<String>, Vec<String>) {
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return (Vec::new(), vec!["state error".to_string()]);
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let list = peers::load_peers();
        let body = json!({
            "id": ev.id,
            "topic": ev.topic,
            "from": from_tail,
            "text": ev.text,
            "at": ev.at,
        })
        .to_string();
        let mut pushed = Vec::new();
        let mut errors = Vec::new();
        for p in &routes.peers {
            if peers::find_peer(&list, &p.name).is_none() {
                continue;
            }
            let url = format!("http://{}/bus", p.addr.trim());
            match signed_post_json(&url, &body, 2500, &p.name, &local_name) {
                Ok(_) => pushed.push(p.name.clone()),
                Err(e) => errors.push(format!("{}: {}", p.name, e)),
            }
        }
        (pushed, errors)
    }

    /// Push queued offline mesh notes to paired PCs. An entry stays queued
    /// until every currently paired peer accepts the signed `/bus` event
    /// (duplicates are safe). With no paired peers the queue stays pending
    /// (capped by `agent_mesh::MAX_OUTBOX`). Stop after the first failed entry
    /// so one background flush costs at most one peer round; the next sync
    /// retries the kept entries.
    pub fn flush_mesh_outbox(&self) -> Value {
        let pending = crate::agent_mesh::outbox_pending();
        if pending.is_empty() {
            return json!({"ok": true, "flushed": 0, "kept": 0, "pushed": [], "errors": []});
        }
        let paired: Vec<String> = peers::load_peers().into_iter().map(|p| p.name).collect();
        let mut done: Vec<String> = Vec::new();
        let mut pushed_peers: Vec<String> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for item in &pending {
            // Reuse the same signed /bus push as live posts. An entry is done
            // only when every paired peer answered ok (at least one peer).
            let ev = crate::bus::BusEvent {
                seq: 0,
                id: item.id.clone(),
                topic: item.topic.clone(),
                from: String::new(),
                text: item.text.clone(),
                at: item.at,
            };
            let (pushed, errs) = self.push_bus_event(&ev, &item.from_tail);
            // Done only when every paired peer accepted; a paired peer with no
            // current route is missing from `pushed` and keeps the entry.
            let all_ok = !paired.is_empty()
                && errs.is_empty()
                && paired
                    .iter()
                    .all(|name| pushed.iter().any(|p| p.eq_ignore_ascii_case(name)));
            for p in pushed {
                if !pushed_peers.iter().any(|x| x == &p) {
                    pushed_peers.push(p);
                }
            }
            if all_ok {
                done.push(item.id.clone());
                continue;
            }
            for e in errs {
                if errors.len() < 8 {
                    errors.push(e);
                }
            }
            break;
        }
        let removed = if done.is_empty() {
            0
        } else {
            crate::agent_mesh::outbox_remove(&done).unwrap_or(0)
        };
        let kept = pending.len().saturating_sub(removed);
        if removed > 0 {
            bd_log!(
                info,
                "control",
                "mesh outbox flushed entries={} kept={} peers={}",
                removed,
                kept,
                pushed_peers.join(",")
            );
        }
        json!({
            "ok": true,
            "flushed": removed,
            "kept": kept,
            "pushed": pushed_peers,
            "errors": errors,
        })
    }

    /// Append one agent-mesh note locally and push its bus event to paired
    /// peers (best effort). Local control only; `/bus` on the peer re-verifies
    /// the signature and never starts a chat or types a prompt.
    pub fn handle_mesh_send(&self, to: &str, text: &str, from: Option<&str>) -> Value {
        let from = from
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("user");
        let ev = match crate::agent_mesh::send(from, to, text, now_ms()) {
            Ok(ev) => ev,
            Err(e) => return err_json(&e),
        };
        let from_tail = ev
            .from
            .rsplit_once('/')
            .map(|(_, tail)| tail)
            .unwrap_or("user")
            .to_string();
        let (pushed, errors) = self.push_bus_event(&ev, &from_tail);
        json!({"ok": true, "event": ev, "pushed": pushed, "errors": errors})
    }

    /// Mirror a short task/memory state event on the shared bus, so other
    /// accounts and paired PCs can see it without polling files. Best effort:
    /// a failed mirror never fails the action, and nothing starts a chat.
    pub(super) fn mirror_bus(&self, topic: &str, text: &str) {
        let local_name = self.local_pc_name();
        let from_label = format!("{}/buffdeck", local_name);
        let at = now_ms();
        let Ok(ev) = crate::bus::append("", topic, &from_label, text, at) else {
            return;
        };
        let _ = self.push_bus_event(&ev, "buffdeck");
        if topic == "tasks" {
            self.sync_local_task_board(&local_name);
        }
    }

    /// Publish changed local tasks as compact `task-board` bus events and push
    /// them to paired PCs. The home PC is the only writer of its task state;
    /// the local `tasks.json` stays the source of truth.
    pub(super) fn sync_local_task_board(&self, local_name: &str) {
        let _sync = TASK_PUBLISH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (routes, mut published) = {
            let Ok(mut g) = self.inner.lock() else {
                return;
            };
            if !g.task_published_loaded {
                g.task_published = crate::autonomy::load_published_tasks();
                g.task_published_loaded = true;
            }
            (g.routes.clone(), g.task_published.clone())
        };
        let tasks = crate::autopilot::list(None, None);
        let now = now_ms();
        let mut local_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut events: Vec<crate::autonomy::TaskBoardEvent> = Vec::new();
        for t in &tasks {
            local_ids.insert(t.id.clone());
            let ev = crate::autonomy::local_task_event(t, local_name, now);
            if published.get(&t.id).copied() == Some(ev.updated_at) {
                continue;
            }
            events.push(ev);
        }
        let mut gone: Vec<String> = published
            .keys()
            .filter(|id| !local_ids.contains(*id))
            .cloned()
            .collect();
        gone.sort();
        for id in gone {
            events.push(crate::autonomy::task_deleted_event(&id, local_name, now));
        }
        if events.is_empty() {
            return;
        }
        let list = peers::load_peers();
        let mut changed = false;
        for ev in &events {
            let Ok(text) = crate::autonomy::task_board_event_json(ev.clone(), now) else {
                break;
            };
            let from = format!("{}/tasks", local_name);
            let Ok(stored) =
                crate::bus::append("", crate::autonomy::TASK_BOARD_TOPIC, &from, &text, now)
            else {
                // Bus rate limit or write error: keep this task unpublished so
                // the next local change retries it.
                break;
            };
            for p in &routes.peers {
                if peers::find_peer(&list, &p.name).is_none() {
                    continue;
                }
                let body = json!({
                    "id": stored.id,
                    "topic": stored.topic,
                    "from": "tasks",
                    "text": stored.text,
                    "at": stored.at,
                })
                .to_string();
                let url = format!("http://{}/bus", p.addr);
                let _ = signed_post_json(&url, &body, 2500, &p.name, local_name);
            }
            if ev.deleted {
                published.remove(&ev.id);
            } else {
                published.insert(ev.id.clone(), ev.updated_at);
            }
            changed = true;
        }
        if changed {
            if let Ok(mut g) = self.inner.lock() {
                g.task_published = published.clone();
            }
            let _ = crate::autonomy::save_published_tasks(&published);
        }
    }

    /// One-line text for a task/memory bus mirror.
    pub(super) fn mirror_line(parts: &[&str]) -> String {
        let joined = parts
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        truncate_chars(&collapse_text(&joined), 240)
    }

    /// `POST /ctl/bus-read`: events after `since`, optionally filtered by topic.
    pub fn handle_bus_read(&self, topic: Option<&str>, since: u64, limit: usize) -> Value {
        let evs = crate::bus::read(topic, since, limit);
        json!({"ok": true, "events": evs, "head": crate::bus::head_seq()})
    }

    /// `POST /ctl/bus-wait`: block until a matching event arrives or the timeout ends.
    pub fn handle_bus_wait(&self, topic: Option<&str>, since: u64, timeout_ms: u64) -> Value {
        let evs = crate::bus::wait(topic, since, timeout_ms);
        let timed_out = evs.is_empty();
        json!({"ok": true, "events": evs, "head": crate::bus::head_seq(), "timed_out": timed_out})
    }

    /// `POST /ctl/bus-status`: event count per topic and the head sequence.
    pub fn handle_bus_status(&self) -> Value {
        let evs = crate::bus::events();
        let mut topics: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for e in &evs {
            *topics.entry(e.topic.clone()).or_insert(0) += 1;
        }
        let list: Vec<Value> = topics
            .into_iter()
            .map(|(t, n)| json!({"topic": t, "count": n}))
            .collect();
        json!({"ok": true, "total": evs.len(), "head": crate::bus::head_seq(), "topics": list})
    }

    /// `POST /ctl/bus-pull`: pull new bus events from paired PCs and merge
    /// them locally (duplicates are ignored). Empty `peer` pulls from every
    /// paired PC. Advances the per-peer cursor to the peer's head.
    pub fn handle_bus_pull(&self, peer: Option<&str>) -> Value {
        // Flush notes queued while this PC's app was closed before pulling.
        let _ = self.flush_mesh_outbox();
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return err_json("state error");
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let list = peers::load_peers();
        let want = peer.map(|s| s.trim()).filter(|s| !s.is_empty());
        if let Some(name) = want {
            let Some(p) = routes.peers.iter().find(|p| p.name == name) else {
                return err_json(&format!("unknown peer {}", name));
            };
            if peers::find_peer(&list, &p.name).is_none() {
                return err_json(&format!("{} is not a paired PC", name));
            }
            return match self.pull_bus_from_peer(&p.name, &p.addr, &local_name) {
                Ok(v) => v,
                Err(e) => err_json(&e),
            };
        }
        let mut results: Vec<Value> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for p in &routes.peers {
            if peers::find_peer(&list, &p.name).is_none() {
                continue;
            }
            match self.pull_bus_from_peer(&p.name, &p.addr, &local_name) {
                Ok(v) => results.push(v),
                Err(e) => errors.push(format!("{}: {}", p.name, e)),
            }
        }
        json!({"ok": true, "results": results, "errors": errors})
    }

    /// Pull bus events from one paired PC since its cursor and merge them.
    /// Side effects of one pulled bus event: coordinator lease and claims from
    /// peers with agent trust.
    pub(super) fn on_pulled_event(
        &self,
        peer: &str,
        event_id: &str,
        topic: &str,
        text: &str,
        now: i64,
    ) {
        if topic != "coordinator" && topic != "claims" && topic != crate::autonomy::TASK_BOARD_TOPIC
        {
            return;
        }
        if !self.peer_trust(peer).allows_chat() {
            return;
        }
        match topic {
            "coordinator" => {
                if let Ok(lease) = serde_json::from_str::<crate::xpc::CoordinatorLease>(text) {
                    let _ = crate::xpc::apply_remote_lease_from(peer, &lease, now_ms());
                }
            }
            "claims" => self.record_remote_claim(peer, text, now),
            crate::autonomy::TASK_BOARD_TOPIC => self.record_remote_task(peer, event_id, text, now),
            _ => {}
        }
    }

    /// Remember one task state event from a paired PC with agent trust. The
    /// home PC is the only writer; conflicts and duplicates are ignored.
    fn record_remote_task(&self, peer: &str, event_id: &str, text: &str, now: i64) {
        match crate::autonomy::apply_remote_task_event(peer, event_id, text, now) {
            Ok(crate::autonomy::TaskApplyOutcome::Applied) => {
                // Redraw the autonomy card on the next app tick.
                if let Ok(mut g) = self.inner.lock() {
                    g.touch();
                }
            }
            Ok(_) => {}
            Err(e) => {
                bd_log!(
                    info,
                    "control",
                    "remote task board event ignored peer={} reason={}",
                    peer,
                    e
                );
            }
        }
    }

    fn pull_bus_from_peer(
        &self,
        peer: &str,
        addr: &str,
        local_name: &str,
    ) -> Result<Value, String> {
        let since = crate::xpc::cursor_for(peer);
        let body = json!({"since": since}).to_string();
        let url = format!("http://{}/bus-pull", addr.trim());
        let resp = signed_post_json(&url, &body, 3000, peer, local_name)?;
        let v: Value = serde_json::from_str(&resp).map_err(|e| e.to_string())?;
        let now = now_ms();
        let mut merged = 0usize;
        let mut count = 0usize;
        let mut last_seq = since;
        let mut stopped = false;
        if let Some(evs) = v.get("events").and_then(|e| e.as_array()) {
            for e in evs {
                let id = e.get("id").and_then(|x| x.as_str()).unwrap_or("");
                let topic = e.get("topic").and_then(|x| x.as_str()).unwrap_or("");
                let from = e.get("from").and_then(|x| x.as_str()).unwrap_or("");
                let raw_text = e.get("text").and_then(|x| x.as_str()).unwrap_or("");
                let raw_at = e.get("at").and_then(|x| x.as_i64()).unwrap_or(0);
                let at = if raw_at > 0 {
                    raw_at.clamp(now - 5 * 60_000, now + 60_000)
                } else {
                    now
                };
                let seq = e.get("seq").and_then(|x| x.as_u64()).unwrap_or(0);
                let text = if topic == crate::autonomy::TASK_BOARD_TOPIC {
                    match crate::autonomy::sanitize_task_board_text(raw_text, now) {
                        Ok(t) => t,
                        Err(err) => {
                            // A malformed structured event will never become valid;
                            // skip it and keep the cursor moving for later events.
                            bd_log!(
                                info,
                                "control",
                                "bus pull from {} skipped bad task-board seq {}: {}",
                                peer,
                                seq,
                                err
                            );
                            count += 1;
                            last_seq = last_seq.max(seq);
                            continue;
                        }
                    }
                } else {
                    raw_text.to_string()
                };
                match crate::bus::append(id, topic, from, &text, at) {
                    Ok(_) => {
                        merged += 1;
                        count += 1;
                        last_seq = last_seq.max(seq);
                        self.on_pulled_event(peer, id, topic, &text, now);
                    }
                    Err(err) if err.contains("duplicate") => {
                        count += 1;
                        last_seq = last_seq.max(seq);
                        self.on_pulled_event(peer, id, topic, &text, now);
                    }
                    Err(err) => {
                        // Stop before this event so the next pull retries it;
                        // the cursor never moves past an event we did not store.
                        bd_log!(
                            error,
                            "control",
                            "bus pull from {} stopped at seq {}: {}",
                            peer,
                            seq,
                            err
                        );
                        stopped = true;
                        break;
                    }
                }
            }
        }
        let head = v.get("head").and_then(|x| x.as_u64()).unwrap_or(0);
        let target = if stopped {
            last_seq
        } else {
            head.max(last_seq)
        };
        let cursor = crate::xpc::set_cursor(peer, target).unwrap_or(target);
        Ok(json!({
            "ok": true,
            "peer": peer,
            "merged": merged,
            "events": count,
            "head": head,
            "cursor": cursor,
        }))
    }

    /// `POST /ctl/coord`: coordinator lease (claim, renew, status, release).
    /// When the caller names a slot, the owner label is derived from it and a
    /// client-supplied owner is ignored.
    pub fn handle_coord(
        &self,
        action: &str,
        owner: Option<&str>,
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
            .unwrap_or(crate::xpc::LEASE_TTL_MS as u64)
            .clamp(1_000, 3_600_000) as i64;
        let now = now_ms();
        match action.trim().to_ascii_lowercase().as_str() {
            "claim" | "renew" => {
                let res = if action.trim().eq_ignore_ascii_case("renew") {
                    crate::xpc::renew(&owner, now, ttl)
                } else {
                    crate::xpc::claim(&owner, now, ttl)
                };
                match res {
                    Ok(lease) => {
                        let text =
                            json!({"owner": lease.owner, "until_ms": lease.until_ms}).to_string();
                        let tail = lease.owner.rsplit('/').next().unwrap_or("user").to_string();
                        if let Ok(ev) =
                            crate::bus::append("", "coordinator", &lease.owner, &text, now)
                        {
                            let (local_name, routes) = {
                                let Ok(g) = self.inner.lock() else {
                                    return json!({"ok": true, "lease": lease});
                                };
                                (g.routes.pc_name.clone(), g.routes.clone())
                            };
                            let local_name = if local_name.trim().is_empty() {
                                config::hostname()
                            } else {
                                local_name.trim().to_string()
                            };
                            let list = peers::load_peers();
                            for p in &routes.peers {
                                if peers::find_peer(&list, &p.name).is_none() {
                                    continue;
                                }
                                let body = json!({
                                    "id": ev.id,
                                    "topic": ev.topic,
                                    "from": tail,
                                    "text": ev.text,
                                    "at": ev.at,
                                })
                                .to_string();
                                let url = format!("http://{}/bus", p.addr);
                                let _ = signed_post_json(&url, &body, 2500, &p.name, &local_name);
                            }
                        }
                        json!({"ok": true, "lease": lease})
                    }
                    Err(e) => err_json(&e),
                }
            }
            "status" => {
                let lease = crate::xpc::load_lease();
                let active = crate::xpc::lease_active(lease.as_ref(), now);
                let lease_value = match &lease {
                    Some(l) => json!(l),
                    None => Value::Null,
                };
                json!({
                    "ok": true,
                    "active": active,
                    "lease": lease_value,
                })
            }
            "release" => {
                let released = crate::xpc::release(&owner, now);
                json!({"ok": true, "released": released, "owner": owner})
            }
            other => err_json(&format!(
                "unknown coord action '{}' (use claim, renew, status, release)",
                other
            )),
        }
    }
}
