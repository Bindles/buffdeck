//! Remote task assign and the periodic task board sync for [`Control`].

use super::super::*;

impl Control {
    /// `POST /task-assign` on this PC's fleet server: a signed request from a
    /// paired PC with agent trust to assign one of this PC's tasks to a local
    /// worker account. The worker PC must be this task's home PC.
    pub fn handle_remote_task_assign(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct AssignIn {
            #[serde(default)]
            id: String,
            #[serde(default)]
            worker: String,
        }
        let Ok(m) = serde_json::from_str::<AssignIn>(body) else {
            return err_json("bad task assign JSON");
        };
        let id = m.id.trim();
        if id.is_empty() {
            return err_json("missing task id");
        }
        let worker = m.worker.trim();
        let Some((pc, slot_raw)) = worker.split_once('/') else {
            return err_json("bad worker (use <PC>/a1..a4)");
        };
        let local_name = self.local_pc_name();
        if !pc.trim().eq_ignore_ascii_case(&local_name) {
            return err_json(&format!(
                "worker must be on the task home PC {}",
                local_name
            ));
        }
        let Some(slot) = crate::mail::parse_slot(slot_raw.trim()) else {
            return err_json("bad worker account (use <PC>/a1..a4)");
        };
        let tag = crate::mail::slot_tag(slot);
        let mut out = self.handle_task_claim(id, &tag);
        let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
        if ok {
            out["home"] = json!(local_name);
            bd_log!(
                info,
                "control",
                "remote task assign accepted peer={} task={} worker={}/{}",
                peer,
                id,
                local_name,
                tag
            );
        } else {
            bd_log!(
                info,
                "control",
                "remote task assign refused peer={} task={} worker={}/{} reason={}",
                peer,
                id,
                local_name,
                tag,
                out.get("error")
                    .and_then(|x| x.as_str())
                    .unwrap_or("refused")
            );
        }
        out
    }

    /// Called by the autonomy card and the app tick. At most every few
    /// seconds, publish local task changes and pull peer bus events in a
    /// background thread so the remote board and LAN mesh notes keep up
    /// without blocking the UI.
    pub fn ensure_task_board_sync(self: &Arc<Self>, now: i64) {
        let last = self.task_board_sync_ms.load(Ordering::Relaxed);
        if now.saturating_sub(last) < 4000 {
            return;
        }
        let (local_name, routes) = {
            let Ok(g) = self.inner.lock() else {
                return;
            };
            (g.routes.pc_name.clone(), g.routes.clone())
        };
        let local_name = if local_name.trim().is_empty() {
            config::hostname()
        } else {
            local_name.trim().to_string()
        };
        let list = peers::load_peers();
        if !routes
            .peers
            .iter()
            .any(|p| peers::find_peer(&list, &p.name).is_some())
        {
            return;
        }
        if self
            .task_board_sync_ms
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let ctl = Arc::clone(self);
        thread::spawn(move || {
            ctl.sync_local_task_board(&local_name);
            let _ = ctl.handle_bus_pull(None);
        });
    }
}
