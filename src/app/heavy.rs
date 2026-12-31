//! Background heavy scan for the idle tick.
//!
//! Agent stats, the agent view and every NEEDS YOU source read files, SQLite
//! state and the inbox. They run together on one worker thread so the UI tick
//! never waits for them. The UI tick polls the result slot, applies it, and
//! writes the small state files.

use crate::control::Control;
use crate::needs_you::NeedSources;
use std::sync::Arc;
use std::time::Instant;

/// One complete heavy scan result, built off the UI thread.
pub struct HeavyScan {
    pub stats: crate::agent_stats::AgentStats,
    pub view: crate::agent_view::AgentView,
    pub needs: NeedSources,
    pub took_ms: f64,
}

/// Read the heavy sources once. Called on the background worker only.
pub fn scan_heavy(
    project: String,
    pc: String,
    control: Arc<Control>,
    now_ms: i64,
) -> HeavyScan {
    let t0 = Instant::now();
    let stats = crate::agent_stats::scan(now_ms);
    let t_stats = t0.elapsed();
    let view = crate::agent_view::scan(now_ms);
    let t_view = t0.elapsed();

    let snap = crate::a2a::load();
    let chat_asks = crate::needs_you::chat_asks_from_a2a(&snap, &project, &pc, now_ms);
    let approvals =
        crate::needs_you::approval_asks(&control.pending_remote_requests(), &project, &pc);
    let tasks_path = crate::autopilot::tasks_path();
    let (blocked_jobs, task_stats) = if tasks_path.exists() {
        let tasks = crate::autopilot::list(None, None);
        (
            crate::needs_you::blocked_jobs(&tasks, &pc),
            crate::needs_you::stats_from_tasks(&tasks, now_ms),
        )
    } else {
        (Vec::new(), crate::needs_you::TaskStats::default())
    };
    let t_a2a = t0.elapsed();

    let flock_root = crate::workers::flock_dir();
    let flock = crate::needs_you::flock_needs(&flock_root, &pc, now_ms);
    let t_flock = t0.elapsed();
    let flock_status = crate::needs_you::read_flock_status(&flock_root);
    let fleet = crate::fleet_core::needs(now_ms);
    let t_end = t0.elapsed();

    let needs = NeedSources {
        fleet,
        chat_asks,
        approvals,
        blocked_jobs,
        flock,
        stats: task_stats,
        flock_status,
    };
    let took_ms = t_end.as_secs_f64() * 1000.0;
    if crate::app::tick::prof_on() {
        crate::app::tick::prof_write(&format!(
            "heavy total={:.1} stats={:.1} view={:.1} a2a_auto={:.1} flock={:.1} status_fleet={:.1}",
            took_ms,
            t_stats.as_secs_f64() * 1000.0,
            (t_view - t_stats).as_secs_f64() * 1000.0,
            (t_a2a - t_view).as_secs_f64() * 1000.0,
            (t_flock - t_a2a).as_secs_f64() * 1000.0,
            (t_end - t_flock).as_secs_f64() * 1000.0,
        ));
    }
    HeavyScan {
        stats,
        view,
        needs,
        took_ms,
    }
}
