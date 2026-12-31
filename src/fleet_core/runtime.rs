use super::*;
use crate::{control::Control, util::now_ms};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    thread,
};

#[derive(Serialize, Deserialize)]
struct Pulse {
    version: u8,
    ack: i64,
    profile: Profile,
    events: Vec<journal::Event>,
}
static ACTIVE: AtomicBool = AtomicBool::new(false);
static URGENT: AtomicBool = AtomicBool::new(false);
pub(super) fn changed() {
    URGENT.store(true, Ordering::Release);
}
static LAST: AtomicI64 = AtomicI64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);

pub(crate) fn receive(peer: &str, body: &str) -> serde_json::Value {
    let apply = || -> Result<()> {
        let peer = key(peer);
        let p: Pulse = serde_json::from_str(body)?;
        if p.version != 1 || p.events.len() > 8 || p.ack < 0 || !ACTIVE.load(Ordering::Acquire) {
            return Err("Fleet unavailable or incompatible pulse".into());
        }
        {
            let v = view();
            if peer == v.local || !v.nodes.contains_key(&peer) {
                return Err("PC not enabled for fleet".into());
            }
        }
        if !p.events.is_empty() {
            journal::receive(&mut database()?, &peer, &p.events)?
        }
        view().nodes.insert(
            peer,
            Node {
                seen: now_ms(),
                profile: p.profile,
                ack: p.ack,
            },
        );
        Ok(())
    };
    match apply() {
        Ok(()) => serde_json::json!({"ok":true}),
        Err(e) => serde_json::json!({"ok":false,"error":e.to_string()}),
    }
}

fn profile(policy: &Policy) -> Profile {
    let scan = crate::workers::running_processes();
    let desktop = scan.ok.then(|| {
        scan.names.iter().any(|s| {
            matches!(
                s.as_str(),
                "freebuff" | "freebuff-deskto" | "freebuff-desktop"
            )
        })
    });
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut tools = BTreeSet::new();
    for name in [
        "cargo", "rustc", "git", "bun", "python", "python3", "go", "cmake", "dotnet", "java", "gcc",
    ] {
        if std::env::split_paths(&path).any(|dir| {
            dir.is_absolute()
                && dir
                    .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
                    .is_file()
        }) {
            tools.insert(name.into());
        }
    }
    Profile {
        paused: false,
        desktop,
        tools,
        work_until_ms: policy.work_until_ms,
    }
}
fn wake_blocked(pc: &str) -> bool {
    matches!(
        key(pc).as_str(),
        "aw" | "chicken" | "bindles-alienware-aurorar13"
    )
}
fn may_wake(v: &View, pc: &str, now: i64) -> bool {
    !wake_blocked(pc)
        && pc != v.local
        && v.policy.wake.get(pc).is_some_and(|w| w.work_until_ms > now)
        && v.nodes.get(pc).is_some_and(|n| {
            n.seen > 0 && now - n.seen >= STALE && n.profile.work_until_ms.is_some_and(|t| t > now)
        })
        && v.jobs.iter().any(|j| {
            project_name(&j.request.text).is_some()
                && j.answer.is_none()
                && j.request.origin == v.local
                && j.request.target == pc
        })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DropJob {
    project: String,
    request: String,
}

fn ingest(dir: &std::path::Path, db: &mut rusqlite::Connection, v: &View, now: i64) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    let mut error = None;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file()
            || path.extension().and_then(|e| e.to_str()) != Some("json")
        {
            continue;
        }
        let mut read = || -> Result<()> {
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if entry.metadata()?.len() > 8192 {
                return Err("Job file exceeds 8 KB".into());
            }
            let drop: DropJob = serde_json::from_slice(&fs::read(&path)?)?;
            if project_name(&drop.request).map(key) != Some(key(&drop.project)) {
                return Err("Request must match the project".into());
            }
            let target = v.route(&drop.project, "", now)?;
            journal::import(db, &v.local, id, &target, &drop.request, now)?;
            fs::rename(&path, path.with_extension("accepted"))?;
            Ok(())
        };
        if let Err(e) = read() {
            error = Some(format!("{}: {e}", entry.file_name().to_string_lossy()))
        }
    }
    if let Some(e) = error {
        return Err(e.into());
    }
    Ok(())
}
fn round(control: &Arc<Control>, now: i64, network: bool) -> Result<()> {
    let (sender, targets) = if network {
        crate::workspace_sync::peer_targets(control)
    } else {
        (control.local_pc_name(), Vec::new())
    };
    let local = key(&sender);
    let policy: Policy = serde_json::from_slice(&fs::read(home().join("fleet-core.json"))?)?;
    let mut db = database()?;
    let paired = crate::peers::load_peers();
    let mut allowed: BTreeSet<_> = paired
        .iter()
        .filter(|p| {
            network && policy.peers.contains(&key(&p.name)) && p.trust.allows_chat() && !p.auto
        })
        .map(|p| key(&p.name))
        .collect();
    let controllers = paired
        .iter()
        .filter(|p| {
            !p.auto
                && p.trust == crate::peers::TrustLevel::Control
                && allowed.contains(&key(&p.name))
        })
        .map(|p| key(&p.name))
        .collect();
    allowed.insert(local.clone());
    let previous = view().nodes.get(&local).cloned().unwrap_or_default();
    static SCANNED: AtomicI64 = AtomicI64::new(0);
    let mut info = if now - SCANNED.load(Ordering::Relaxed) >= 20_000 || previous.seen == 0 {
        SCANNED.store(now, Ordering::Relaxed);
        profile(&policy)
    } else {
        Profile {
            work_until_ms: policy.work_until_ms,
            ..previous.profile
        }
    };
    info.paused = commands::apply(&mut db, &local, &controllers, now)?;
    let mut v = {
        let mut v = view();
        v.local = local.clone();
        v.nodes.retain(|pc, _| allowed.contains(pc));
        for pc in allowed {
            v.nodes.entry(pc).or_default();
        }
        v.nodes.insert(
            local.clone(),
            Node {
                seen: now,
                profile: info.clone(),
                ack: 0,
            },
        );
        v.policy = policy;
        v.clone()
    };
    let error = ingest(&home().join("fleet-inbox"), &mut db, &v, now)
        .err()
        .map(|e| e.to_string());
    v.jobs = journal::jobs(&db)?;
    {
        let mut current = view();
        current.jobs = v.jobs.clone();
        current.error = error;
    }
    for (pc, wake) in &v.policy.wake {
        if may_wake(&v, pc, now)
            && crate::wake::normalize_mac(&wake.mac).is_some()
            && let Some(job) = v.jobs.iter().find(|j| {
                project_name(&j.request.text).is_some()
                    && j.request.origin == local
                    && j.request.target == *pc
            })
            && job.answer.is_none()
            && journal::reserve_wake(&db, pc, &job.request.id, now)?
        {
            let _ = crate::wake::wake(&wake.mac);
        }
    }
    // A dead address must never delay the next peer. No state is accepted
    // from HTTP responses. Acknowledgements arrive via signed reverse POSTs.
    for target in targets {
        let pc = key(&target.name);
        let Some(node) = v.nodes.get(&pc) else {
            continue;
        };
        if pc == local {
            continue;
        }
        let pulse = Pulse {
            version: 1,
            ack: journal::cursor(&db, &pc)?,
            profile: info.clone(),
            events: journal::batch(&db, &local, node.ack)?,
        };
        let body = serde_json::to_string(&pulse)?;
        let from = sender.clone();
        thread::spawn(move || {
            let url = format!("http://{}/fleet-pulse", target.addr);
            let _ = crate::control::signed_post_json(&url, &body, 1800, &target.name, &from);
        });
    }
    Ok(())
}

pub(crate) fn tick(control: &Arc<Control>, enabled: bool, now: i64) -> bool {
    let dirty = DIRTY.swap(false, Ordering::Relaxed);

    // Coalesce a burst, but don't make new work wait an idle heartbeat.
    let interval = if URGENT.load(Ordering::Acquire) {
        500
    } else {
        15000
    };
    if (0..interval).contains(&(now - LAST.load(Ordering::Relaxed)))
        || BUSY.swap(true, Ordering::AcqRel)
    {
        return dirty;
    }
    LAST.store(now, Ordering::Relaxed);
    URGENT.store(false, Ordering::Release);
    let on = home().join("fleet-core.json").is_file();
    if !on {
        ACTIVE.store(false, Ordering::Release);
        BUSY.store(false, Ordering::Release);
        let mut v = view();
        if !v.local.is_empty() || v.error.is_some() {
            *v = View::default();
            return true;
        }
        return dirty;
    }
    let ctl = control.clone();
    thread::spawn(move || {
        if let Err(e) = round(&ctl, now, enabled) {
            *view() = View {
                error: Some(e.to_string()),
                ..Default::default()
            };
        }
        DIRTY.store(true, Ordering::Release);
        ACTIVE.store(enabled, Ordering::Release);
        BUSY.store(false, Ordering::Release);
    });
    dirty
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drop_is_durable_even_after_file_reappears() {
        let dir = std::env::temp_dir().join(format!("fleet-drop-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("1234567890abcdef1234567890abcdef.json");
        let mut v = View {
            local: "pc".into(),
            ..Default::default()
        };
        v.policy.projects.insert(
            "demo".into(),
            Project {
                owner: "pc".into(),
                ..Default::default()
            },
        );
        for _ in 0..2 {
            let mut db = journal::open(&dir.join("test.db")).unwrap();
            fs::write(&path, r#"{"project":"demo","request":"work on demo"}"#).unwrap();
            ingest(&dir, &mut db, &v, 1).unwrap();
            assert_eq!(journal::jobs(&db).unwrap().len(), 1);
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn wake_requires_work_and_two_live_budgets() {
        let mut v = View {
            local: "a".into(),
            ..Default::default()
        };
        let mut db = journal::open(std::path::Path::new(":memory:")).unwrap();
        v.policy.wake.insert(
            "b".into(),
            Wake {
                mac: String::new(),
                work_until_ms: 30000,
            },
        );
        v.nodes.insert(
            "b".into(),
            Node {
                seen: 1,
                ..Default::default()
            },
        );
        assert!(!may_wake(&v, "b", 20000));
        journal::submit(&mut db, "a", "b", "work on demo", 10).unwrap();
        v.jobs = journal::jobs(&db).unwrap();
        assert!(!may_wake(&v, "b", 20000));
        v.nodes.get_mut("b").unwrap().profile.work_until_ms = Some(29000);
        assert!(may_wake(&v, "b", 20000));
        assert!(!may_wake(&v, "b", 29000));
        assert!(
            wake_blocked("AW")
                && wake_blocked("chicken")
                && wake_blocked("bindles-alienware-aurorar13")
        );
        assert!(journal::reserve_wake(&db, "b", "job", 20000).unwrap());
        assert!(!journal::reserve_wake(&db, "b", "job", 21000).unwrap());
    }
}
