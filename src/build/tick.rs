//! Build state machine: tick, finalize, review task creation and failure
//! recovery.

use super::*;
use crate::autopilot::{self, NewTask, Task};

fn build_review_detail(b: &Build, work: &[&Task], failed: &[&Task]) -> String {
    let mut s = format!("Goal for build {}: {}", b.id, b.goal);
    if !b.verify.trim().is_empty() {
        s.push_str(&format!(". Verify command: {}", b.verify));
    }
    if !failed.is_empty() {
        let list: Vec<String> = failed
            .iter()
            .take(4)
            .map(|t| {
                let tail = if t.result.trim().is_empty() {
                    t.check.trim().to_string()
                } else {
                    t.result.clone()
                };
                format!(
                    "{} ({}) {}",
                    t.id,
                    one_line(&t.title, 50),
                    one_line(&tail, 100)
                )
            })
            .collect();
        s.push_str(&format!(
            ". Failed tasks to recover: {}. Reopen each failed task with buffdeck-msg task reopen <id> before closing this review; a new fix task does not clear a failed task.",
            list.join(" | ")
        ));
    } else if work.is_empty() {
        s.push_str(". The planning step added no follow-up tasks. Do the work yourself or add tasks, then close this review.");
    } else {
        s.push_str(&format!(
            ". All {} task(s) closed. Review the result, fix gaps, or add follow-up tasks if needed.",
            work.len()
        ));
    }
    s
}

fn set_progress_fields(b: &mut Build, phase: &str, changed: &mut bool, at: i64) {
    if b.phase != phase {
        b.phase = phase.to_string();
        b.updated_at = at;
        *changed = true;
    }
}

fn finalize(
    f: &mut BuildsFile,
    id: &str,
    status: &str,
    result: &str,
    at: i64,
    changed: &mut bool,
) -> Result<Build, String> {
    let Some(b) = f.builds.iter_mut().find(|b| b.id == id) else {
        return Err("build not found".into());
    };
    b.status = status.to_string();
    b.phase = status.to_string();
    b.result = one_line(result, crate::autopilot::MAX_RESULT_CHARS);
    b.review_task_id.clear();
    b.updated_at = at;
    *changed = true;
    let out = b.clone();
    let from = if out.from.trim().is_empty() {
        "buffdeck".to_string()
    } else {
        out.from.clone()
    };
    let text = format!(
        "build {} {}: {} — {}",
        out.id,
        out.status,
        out.title,
        if out.result.is_empty() {
            "no result"
        } else {
            &out.result
        }
    );
    let _ = crate::memory::add("status", &out.project, &from, &text, at);
    Ok(out)
}

/// After a build was finalized as failed, try one capped recovery pass (AM7):
/// when neither the build nor any of its failed tasks used a recovery pass on
/// the current local day, reopen the failed task(s) with fresh tries,
/// reactivate the build in the right phase, write memory notes, and return the
/// updated build plus the number of reopened tasks.
fn try_recover_failed_build(
    f: &mut BuildsFile,
    failed: &Build,
    at: i64,
    changed: &mut bool,
) -> (Build, usize) {
    let failed_tasks: Vec<Task> = autopilot::list(None, None)
        .into_iter()
        .filter(|t| t.build_id == failed.id && t.status == "failed")
        .collect();
    if failed_tasks.is_empty() {
        return (failed.clone(), 0);
    }
    let mut keys: Vec<String> = Vec::with_capacity(failed_tasks.len() + 1);
    keys.push(format!("build:{}", failed.id));
    for t in &failed_tasks {
        keys.push(format!("task:{}", t.id));
    }
    if !crate::autonomy::reserve_recovery(&keys, at) {
        return (failed.clone(), 0);
    }
    let mut reopened: Vec<Task> = Vec::new();
    let mut not_reopened: Vec<String> = Vec::new();
    for t in &failed_tasks {
        match autopilot::reopen_recovered(&t.id, at) {
            Ok(r) => {
                let text = format!(
                    "task {} recovered (build {}) with fresh tries: {}",
                    r.id,
                    failed.id,
                    one_line(&r.title, 120)
                );
                let _ = crate::memory::add("recovery", &r.project, "buffdeck", &text, at);
                reopened.push(r);
            }
            Err(_) => not_reopened.push(format!("task:{}", t.id)),
        }
    }
    if reopened.is_empty() {
        // Nothing reopened: drop the whole reservation so a failed reopen
        // does not burn today's pass for the build or its tasks.
        crate::autonomy::release_recovery(&keys);
        return (failed.clone(), 0);
    }
    if !not_reopened.is_empty() {
        // Keep the passes for the build and the reopened tasks only.
        crate::autonomy::release_recovery(&not_reopened);
    }
    let review_reopened = reopened.iter().find(|t| t.stage == "review").cloned();
    let plan_reopened = reopened.iter().any(|t| t.stage == "plan");
    let Some(b) = f.builds.iter_mut().find(|b| b.id == failed.id) else {
        return (failed.clone(), 0);
    };
    b.status = "active".into();
    b.phase = if plan_reopened {
        "plan".into()
    } else if let Some(rv) = &review_reopened {
        b.review_task_id = rv.id.clone();
        "review".into()
    } else {
        "work".into()
    };
    b.result = format!(
        "recovered after failure ({} task(s) reopened): {}",
        reopened.len(),
        one_line(&failed.result, 180)
    );
    b.updated_at = at;
    *changed = true;
    let out = b.clone();
    let text = format!(
        "build {} recovered ({} task(s) reopened): {}",
        out.id,
        reopened.len(),
        one_line(&out.title, 120)
    );
    let _ = crate::memory::add("recovery", &out.project, "buffdeck", &text, at);
    (out, reopened.len())
}

/// Advance one build's state machine from its task list. Creates a review task
/// or closes the build when all tasks are terminal. Never runs verify commands.
pub fn tick(id: &str, at: i64) -> Result<BuildTick, String> {
    let id = clean_id(id);
    let all = autopilot::list(None, None);
    let _guard = BUILDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = load_file();
    let Some(b) = f.builds.iter().find(|b| b.id == id).cloned() else {
        return Err("build not found".into());
    };
    if b.status != "active" {
        return Ok(BuildTick {
            build: b,
            ..BuildTick::default()
        });
    }
    let tasks: Vec<Task> = all.iter().filter(|t| t.build_id == id).cloned().collect();
    let plan = tasks
        .iter()
        .find(|t| t.id == b.plan_task_id || t.stage == "plan");
    if let Some(p) = plan
        && p.status == "failed"
    {
        let tail = if p.result.trim().is_empty() {
            p.check.trim()
        } else {
            p.result.as_str()
        };
        let result = format!("plan task failed: {}", one_line(tail, 160));
        let mut plan_changed = false;
        let out = finalize(&mut f, &id, "failed", &result, at, &mut plan_changed)?;
        let (out, recovered) = try_recover_failed_build(&mut f, &out, at, &mut plan_changed);
        drop(_guard);
        let _ = save_file(&f);
        let _ = write_report_for(&id);
        let note = if recovered > 0 {
            format!(
                "build {} recovered ({} task(s) reopened)",
                out.id, recovered
            )
        } else {
            format!("build {} failed", out.id)
        };
        return Ok(BuildTick {
            build: out,
            changed: plan_changed,
            created_task: None,
            note,
        });
    }
    let plan_done = plan.map(autopilot::is_verified_done).unwrap_or(true);
    let work: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.stage != "plan" && t.stage != "review")
        .collect();
    let any_active = |list: &[&Task]| {
        list.iter()
            .any(|t| matches!(t.status.as_str(), "pending" | "claimed" | "verifying"))
    };
    let failed: Vec<&Task> = work
        .iter()
        .filter(|t| t.status == "failed")
        .copied()
        .collect();
    let mut changed = false;
    let mut created: Option<Task> = None;
    let mut note = String::new();

    if !plan_done {
        set_progress_fields(
            f.builds.iter_mut().find(|x| x.id == id).unwrap(),
            "plan",
            &mut changed,
            at,
        );
    } else if !b.review_task_id.is_empty() {
        let rtask = tasks.iter().find(|t| t.id == b.review_task_id);
        match rtask {
            Some(r) if matches!(r.status.as_str(), "pending" | "claimed" | "verifying") => {
                set_progress_fields(
                    f.builds.iter_mut().find(|x| x.id == id).unwrap(),
                    "review",
                    &mut changed,
                    at,
                );
            }
            Some(r) => {
                // Review finished. If it added a new build task, continue the loop.
                if any_active(&work) || work.iter().any(|t| t.status == "pending") {
                    let b = f.builds.iter_mut().find(|x| x.id == id).unwrap();
                    b.review_task_id.clear();
                    b.round = b.round.saturating_add(1).max(1);
                    b.phase = "work".into();
                    b.updated_at = at;
                    changed = true;
                    note = format!("build {} review added follow-up work", id);
                } else if r.status == "failed" {
                    let tail = if r.result.trim().is_empty() {
                        r.check.trim()
                    } else {
                        r.result.as_str()
                    };
                    let result = format!("review failed: {}", one_line(tail, 160));
                    let out = finalize(&mut f, &id, "failed", &result, at, &mut changed)?;
                    let (out, recovered) = try_recover_failed_build(&mut f, &out, at, &mut changed);
                    drop(_guard);
                    let _ = save_file(&f);
                    let _ = write_report_for(&id);
                    let note = if recovered > 0 {
                        format!(
                            "build {} recovered ({} task(s) reopened)",
                            out.id, recovered
                        )
                    } else {
                        format!("build {} failed", out.id)
                    };
                    return Ok(BuildTick {
                        build: out,
                        changed,
                        created_task: None,
                        note,
                    });
                } else {
                    let failed_now: Vec<&Task> = work
                        .iter()
                        .filter(|t| t.status == "failed")
                        .copied()
                        .collect();
                    let (status, result) = if !failed_now.is_empty() {
                        let first = failed_now
                            .iter()
                            .map(|t| {
                                let tail = if t.result.trim().is_empty() {
                                    t.check.trim()
                                } else {
                                    t.result.as_str()
                                };
                                format!("{}: {}", t.id, one_line(tail, 100))
                            })
                            .collect::<Vec<_>>()
                            .join("; ");
                        (
                            "failed",
                            format!("{} task(s) failed: {}", failed_now.len(), first),
                        )
                    } else {
                        let res = if r.result.trim().is_empty() {
                            "all tasks done and verified".to_string()
                        } else {
                            r.result.clone()
                        };
                        ("done", res)
                    };
                    let out = finalize(&mut f, &id, status, &result, at, &mut changed)?;
                    let (out, recovered) = if out.status == "failed" {
                        try_recover_failed_build(&mut f, &out, at, &mut changed)
                    } else {
                        (out, 0)
                    };
                    note = if recovered > 0 {
                        format!(
                            "build {} recovered ({} task(s) reopened)",
                            out.id, recovered
                        )
                    } else {
                        format!("build {} {}", out.id, out.status)
                    };
                    drop(_guard);
                    let _ = save_file(&f);
                    let _ = write_report_for(&id);
                    return Ok(BuildTick {
                        build: out,
                        changed,
                        created_task: None,
                        note,
                    });
                }
            }
            None => {
                let b = f.builds.iter_mut().find(|x| x.id == id).unwrap();
                b.review_task_id.clear();
                b.updated_at = at;
                changed = true;
            }
        }
    } else if any_active(&work) {
        set_progress_fields(
            f.builds.iter_mut().find(|x| x.id == id).unwrap(),
            "work",
            &mut changed,
            at,
        );
    } else {
        // All work tasks are terminal (or the plan added none).
        let can_review = b.review && b.round <= b.max_rounds;
        let all_done = work.iter().all(|t| autopilot::is_verified_done(t));
        if can_review {
            let title_prefix = if failed.is_empty() {
                "Review"
            } else {
                "Recover"
            };
            let detail = build_review_detail(&b, &work, &failed);
            match autopilot::add_full(
                &NewTask {
                    title: format!("{}: {}", title_prefix, b.title),
                    detail,
                    project: b.project.clone(),
                    from: b.from.clone(),
                    priority: "high".into(),
                    build_id: b.id.clone(),
                    stage: "review".into(),
                    folder: b.folder.clone(),
                    verify: b.verify.clone(),
                    depends_on: Vec::new(),
                    source: String::new(),
                },
                at,
            ) {
                Ok(t) => {
                    let b = f.builds.iter_mut().find(|x| x.id == id).unwrap();
                    b.review_task_id = t.id.clone();
                    b.phase = "review".into();
                    b.updated_at = at;
                    changed = true;
                    created = Some(t);
                    note = format!("build {} review task created", id);
                }
                Err(e) => {
                    let out = finalize(&mut f, &id, "failed", &e, at, &mut changed)?;
                    let (out, recovered) = try_recover_failed_build(&mut f, &out, at, &mut changed);
                    note = if recovered > 0 {
                        format!(
                            "build {} recovered ({} task(s) reopened)",
                            out.id, recovered
                        )
                    } else {
                        format!("build {} failed: {}", out.id, e)
                    };
                    drop(_guard);
                    let _ = save_file(&f);
                    let _ = write_report_for(&id);
                    return Ok(BuildTick {
                        build: out,
                        changed,
                        created_task: None,
                        note,
                    });
                }
            }
        } else if !failed.is_empty() {
            let first = failed
                .iter()
                .map(|t| {
                    let tail = if t.result.trim().is_empty() {
                        t.check.trim()
                    } else {
                        t.result.as_str()
                    };
                    format!("{}: {}", t.id, one_line(tail, 100))
                })
                .collect::<Vec<_>>()
                .join("; ");
            let out = finalize(
                &mut f,
                &id,
                "failed",
                &format!("{} task(s) failed: {}", failed.len(), first),
                at,
                &mut changed,
            )?;
            let (out, recovered) = try_recover_failed_build(&mut f, &out, at, &mut changed);
            drop(_guard);
            let _ = save_file(&f);
            let _ = write_report_for(&id);
            let note = if recovered > 0 {
                format!(
                    "build {} recovered ({} task(s) reopened)",
                    out.id, recovered
                )
            } else {
                format!("build {} failed", out.id)
            };
            return Ok(BuildTick {
                build: out,
                changed,
                created_task: None,
                note,
            });
        } else if all_done {
            let result = if work.is_empty() {
                "plan finished; no follow-up tasks".to_string()
            } else {
                "all tasks done and verified".to_string()
            };
            let out = finalize(&mut f, &id, "done", &result, at, &mut changed)?;
            drop(_guard);
            let _ = save_file(&f);
            let _ = write_report_for(&id);
            return Ok(BuildTick {
                build: out.clone(),
                changed,
                created_task: None,
                note: format!("build {} done", out.id),
            });
        }
    }

    let build = f.builds.iter().find(|x| x.id == id).cloned().unwrap_or(b);
    if changed {
        let _ = save_file(&f);
    }
    Ok(BuildTick {
        build,
        changed,
        created_task: created,
        note,
    })
}
