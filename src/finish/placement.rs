//! BUFFDECK-FINISH wave E1: placement, leases, handoff and audit (§3).

//!

//! Pure decision layer. It reads inventory snapshots and active leases and

//! returns plans, receipts and lease state. It never installs tools, opens a

//! port, sends a prompt or writes project files. Writes happen only through

//! `apply_plan`, which re-runs every hard guard first.

use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

/// A PC heartbeat older than this is stale and cannot take new work.

pub const HEARTBEAT_FRESH_MS: i64 = 90_000;

/// Default lease length; renewed only on a valid heartbeat.

pub const LEASE_MS: i64 = 120_000;

/// Most jobs compared in one global batch (§3: up to four workers).

pub const MAX_BATCH: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]

pub enum WorkClass {
    Build,

    Review,

    Test,

    Evidence,

    Docs,
}

impl WorkClass {
    /// Writes change a tree; reads inspect an authorized immutable revision.

    pub fn is_write(self) -> bool {
        matches!(self, WorkClass::Build | WorkClass::Test)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]

pub enum ToolState {
    Preferred,

    Allowed,

    Missing,

    Forbidden,

    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]

pub struct ToolInstall {
    pub id: String,

    #[serde(default)]
    pub version: Option<String>,

    #[serde(default)]
    pub capabilities: Vec<String>,

    pub state: ToolState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]

pub enum QuotaState {
    Available { units_left: f64 },

    Exhausted,

    Unknown,

    PaidOnly,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]

pub struct ToolNeed {
    pub id: String,

    #[serde(default)]
    pub min_version: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]

pub struct PcInventory {
    pub machine_id: String,

    pub alias: String,

    pub os: String,

    #[serde(default)]
    pub arch: String,

    #[serde(default)]
    pub trusted: bool,

    pub last_heartbeat_ms: i64,

    #[serde(default)]
    pub allowed_work: Vec<WorkClass>,

    #[serde(default = "one")]
    pub capacity: u8,

    #[serde(default)]
    pub tools: Vec<ToolInstall>,

    #[serde(default)]
    pub project_access: Vec<String>,

    #[serde(default)]
    pub quotas: BTreeMap<String, QuotaState>,

    #[serde(default)]
    pub policy_revision: u32,

    #[serde(default)]
    pub active_projects: Vec<String>,

    #[serde(default)]
    pub warm_cache: Vec<String>,

    #[serde(default)]
    pub priority_rank: u32,
}

fn one() -> u8 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]

pub struct PlacementRequest {
    pub request_id: String,

    /// Existing project id, or `None` for a new project.

    #[serde(default)]
    pub project: Option<String>,

    /// Home PC of an existing project, when known.

    #[serde(default)]
    pub home_pc: Option<String>,

    pub work_class: WorkClass,

    #[serde(default)]
    pub required_tools: Vec<ToolNeed>,

    /// Provider whose allowance this job would spend, when known.

    #[serde(default)]
    pub provider: Option<String>,

    /// True when the route costs money; paid routes are never chosen.

    #[serde(default)]
    pub paid_route: bool,

    /// Freebuff and other human-started work needs a person present.

    #[serde(default)]
    pub human_only_start: bool,

    /// Project path and consent are authorized for this job.

    #[serde(default = "yes")]
    pub authorized: bool,

    /// Explicit urgent user pin for one PC (overrides soft ranking only).

    #[serde(default)]
    pub urgent_pin_pc: Option<String>,

    #[serde(default)]
    pub estimated_minutes: u32,
}

fn yes() -> bool {
    true
}

impl PlacementRequest {
    pub fn build(request_id: &str, project: Option<&str>, tools: &[&str]) -> Self {
        PlacementRequest {
            request_id: request_id.to_string(),

            project: project.map(|s| s.to_string()),

            home_pc: None,

            work_class: WorkClass::Build,

            required_tools: tools
                .iter()
                .map(|t| ToolNeed {
                    id: t.to_string(),
                    min_version: None,
                })
                .collect(),

            provider: None,

            paid_route: false,

            human_only_start: false,

            authorized: true,

            urgent_pin_pc: None,

            estimated_minutes: 10,
        }
    }
}

/// Why one PC (or a whole request) cannot take a job. A receipt always lists

/// these, so a spare PC's ineligibility is inspectable.

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]

pub struct Rejection {
    pub code: String,

    pub detail: String,
}

impl Rejection {
    pub fn new(code: &str, detail: impl Into<String>) -> Self {
        Rejection {
            code: code.to_string(),
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]

pub enum LeaseState {
    Active,

    Expired,

    Released,

    Completed,

    Quarantined,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]

pub struct Lease {
    pub job_id: String,

    pub attempt_id: String,

    pub request_id: String,

    pub owner_pc: String,

    pub project: Option<String>,

    pub work_class: WorkClass,

    pub base_revision: String,

    pub generation: u64,

    pub granted_at_ms: i64,

    pub expires_at_ms: i64,

    pub state: LeaseState,
}

impl Lease {
    pub fn is_active(&self, now: i64) -> bool {
        self.state == LeaseState::Active && self.expires_at_ms > now
    }
}

fn version_parts(v: &str) -> Vec<u64> {
    v.trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect()
}

/// True when `have` is at least `need` in dotted numeric order.

pub fn version_at_least(have: &str, need: &str) -> bool {
    let h = version_parts(have);

    let n = version_parts(need);

    if n.is_empty() {
        return true;
    }

    for i in 0..h.len().max(n.len()) {
        let a = h.get(i).copied().unwrap_or(0);

        let b = n.get(i).copied().unwrap_or(0);

        if a != b {
            return a > b;
        }
    }

    true
}

/// Writes conflict with writes on the same project. Reads never block a

/// build on another PC: a review or build runs against an immutable revision.

pub fn conflicts(a: WorkClass, b: WorkClass) -> bool {
    a.is_write() && b.is_write()
}

/// Hard guards for one PC, with no mutation. Returns every reason, so the

/// audit can explain all of them at once.

pub fn check_pc(
    pc: &PcInventory,

    req: &PlacementRequest,

    active: &[Lease],

    now: i64,
) -> Vec<Rejection> {
    let mut out = Vec::new();

    if !pc.trusted {
        out.push(Rejection::new(
            "untrusted",
            format!("{} is not a trusted PC", pc.alias),
        ));
    }

    let age = now - pc.last_heartbeat_ms;

    if age > HEARTBEAT_FRESH_MS {
        out.push(Rejection::new(
            "stale",
            format!(
                "{} last heartbeat {} ms ago (> {} ms)",
                pc.alias,
                age.max(0),
                HEARTBEAT_FRESH_MS
            ),
        ));
    }

    if !req.authorized {
        out.push(Rejection::new(
            "not_authorized",
            "path or consent is not authorized for this job",
        ));
    }

    if req.human_only_start {
        out.push(Rejection::new(
            "human_only_start",
            "job needs a person to start it",
        ));
    }

    if !pc.allowed_work.is_empty() && !pc.allowed_work.contains(&req.work_class) {
        out.push(Rejection::new(
            "work_class",
            format!(
                "{} is not allowed to do {:?} work",
                pc.alias, req.work_class
            ),
        ));
    }

    if let Some(project) = &req.project {
        if !pc.project_access.is_empty() && !pc.project_access.contains(project) {
            out.push(Rejection::new(
                "no_project_access",
                format!("{} has no access to project {}", pc.alias, project),
            ));
        }

        if req.work_class.is_write() {
            if let Some(home) = &req.home_pc {
                if home != &pc.machine_id {
                    out.push(Rejection::new(

                        "not_project_home",

                        format!(

                            "project {} stays at home {}; {} cannot write it without an approved move",

                            project, home, pc.alias

                        ),

                    ));
                }
            }
        }
    }

    for need in &req.required_tools {
        match pc.tools.iter().find(|t| t.id == need.id) {
            None => out.push(Rejection::new(
                "tool_missing",
                format!("{} has no approved {} install", pc.alias, need.id),
            )),

            Some(t) => match t.state {
                ToolState::Forbidden => out.push(Rejection::new(
                    "tool_forbidden",
                    format!("{} is forbidden on {}", need.id, pc.alias),
                )),

                ToolState::Missing | ToolState::Unknown => out.push(Rejection::new(
                    if t.state == ToolState::Missing {
                        "tool_missing"
                    } else {
                        "tool_unknown"
                    },
                    format!("{} is not usable on {} ({:?})", need.id, pc.alias, t.state),
                )),

                ToolState::Allowed | ToolState::Preferred => {
                    if let Some(min) = &need.min_version {
                        match &t.version {
                            Some(have) if version_at_least(have, min) => {}

                            Some(have) => out.push(Rejection::new(
                                "tool_version",
                                format!(
                                    "{} on {} is {}, needs at least {}",
                                    need.id, pc.alias, have, min
                                ),
                            )),

                            None => out.push(Rejection::new(
                                "tool_version",
                                format!(
                                    "{} version on {} is unknown, needs at least {}",
                                    need.id, pc.alias, min
                                ),
                            )),
                        }
                    }
                }
            },
        }
    }

    if req.paid_route {
        out.push(Rejection::new(
            "paid_route",
            "paid routes are never selected automatically",
        ));
    } else if let Some(provider) = &req.provider {
        match pc.quotas.get(provider) {
            Some(QuotaState::Exhausted) => out.push(Rejection::new(
                "quota_exhausted",
                format!("{} allowance for {} is exhausted", pc.alias, provider),
            )),

            Some(QuotaState::PaidOnly) => out.push(Rejection::new(
                "paid_route",
                format!("{} has only a paid route for {}", pc.alias, provider),
            )),

            Some(QuotaState::Available { units_left }) if *units_left <= 0.0 => {
                out.push(Rejection::new(
                    "quota_exhausted",
                    format!("{} allowance for {} is empty", pc.alias, provider),
                ))
            }

            _ => {}
        }
    }

    let mine: Vec<&Lease> = active
        .iter()
        .filter(|l| l.is_active(now) && l.owner_pc == pc.machine_id)
        .collect();

    if mine.len() >= pc.capacity as usize {
        out.push(Rejection::new(
            "capacity_full",
            format!(
                "{} already holds {} active lease(s) (capacity {})",
                pc.alias,
                mine.len(),
                pc.capacity
            ),
        ));
    }

    let conflicting: Vec<&Lease> = active
        .iter()
        .filter(|l| {
            l.is_active(now)
                && l.project.is_some()
                && l.project == req.project
                && conflicts(l.work_class, req.work_class)
        })
        .collect();

    if let Some(l) = conflicting.first() {
        out.push(Rejection::new(
            "conflicting_lease",
            format!(
                "project {} has active {:?} lease {} on {} (generation {})",
                req.project.as_deref().unwrap_or("?"),
                l.work_class,
                l.job_id,
                l.owner_pc,
                l.generation
            ),
        ));
    }

    out
}

fn tool_primary(pc: &PcInventory, req: &PlacementRequest) -> bool {
    req.required_tools.iter().any(|need| {
        pc.tools
            .iter()
            .any(|t| t.id == need.id && t.state == ToolState::Preferred)
    })
}

/// Soft score for an eligible PC: urgent pin first, then preferred tool,

/// headroom, priority rank, warm cache, similar project ownership, then

/// machine id for a stable result. Higher is better.

pub fn score_pc(pc: &PcInventory, req: &PlacementRequest, active: &[Lease], now: i64) -> i64 {
    let mine = active
        .iter()
        .filter(|l| l.is_active(now) && l.owner_pc == pc.machine_id)
        .count() as i64;

    let headroom = pc.capacity as i64 - mine;

    let warm = req
        .project
        .as_ref()
        .map(|p| pc.warm_cache.contains(p))
        .unwrap_or(false);

    let similar = req
        .project
        .as_ref()
        .map(|p| pc.active_projects.contains(p))
        .unwrap_or(false);

    let pin = req.urgent_pin_pc.as_deref() == Some(pc.machine_id.as_str());

    let mut score = 0i64;

    if pin {
        score += 100_000;
    }

    if tool_primary(pc, req) {
        score += 1_000;
    }

    score += headroom * 50;

    score += 30i64.saturating_sub(pc.priority_rank as i64);

    if warm {
        score += 20;
    }

    if similar {
        score += 10;
    }

    // Stable tie break: earlier machine id gets a small bonus (max 9).

    let id_bonus = pc
        .machine_id
        .bytes()
        .take(3)
        .fold(0i64, |a, b| a.wrapping_mul(31).wrapping_add(b as i64));

    score += 900 - id_bonus.rem_euclid(900);

    score
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]

pub struct RejectedPc {
    pub machine_id: String,

    pub alias: String,

    pub reasons: Vec<Rejection>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]

pub struct Route {
    pub machine_id: String,

    pub alias: String,

    pub tool_versions: Vec<(String, String)>,

    pub notes: Vec<String>,
}

/// Plain audit receipt: chosen route, tool versions, rejected alternatives

/// and the next retry trigger.

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]

pub struct AuditReceipt {
    pub request_id: String,

    pub chosen: Option<Route>,

    pub rejected: Vec<RejectedPc>,

    pub next_retry: Option<String>,

    pub generated_at_ms: i64,
}

impl AuditReceipt {
    pub fn to_text(&self) -> String {
        let mut s = String::new();

        match &self.chosen {
            Some(r) => {
                s.push_str(&format!(
                    "{} -> {} ({})\n",
                    self.request_id, r.alias, r.machine_id
                ));

                for (id, v) in &r.tool_versions {
                    s.push_str(&format!("  tool {} {}\n", id, v));
                }

                for n in &r.notes {
                    s.push_str(&format!("  note: {}\n", n));
                }
            }

            None => s.push_str(&format!("{} -> no eligible PC\n", self.request_id)),
        }

        for r in &self.rejected {
            let codes: Vec<String> = r
                .reasons
                .iter()
                .map(|x| format!("{}: {}", x.code, x.detail))
                .collect();

            s.push_str(&format!("  rejected {}: {}\n", r.alias, codes.join("; ")));
        }

        if let Some(t) = &self.next_retry {
            s.push_str(&format!("  next retry: {}\n", t));
        }

        s
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]

pub struct Assignment {
    pub request_id: String,

    pub machine_id: String,

    pub alias: String,

    pub work_class: WorkClass,

    pub project: Option<String>,

    pub score: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]

pub struct BatchPlan {
    pub assignments: Vec<Option<Assignment>>,

    pub receipts: Vec<AuditReceipt>,

    /// Dry-run plans never write; `apply_plan` is the only writer.
    pub writes_enabled: bool,
}

fn route_for(pc: &PcInventory, req: &PlacementRequest) -> Route {
    let mut tool_versions = Vec::new();

    for need in &req.required_tools {
        if let Some(t) = pc.tools.iter().find(|t| t.id == need.id) {
            let v = t.version.clone().unwrap_or_else(|| "unknown".into());

            tool_versions.push((t.id.clone(), v));
        }
    }

    let mut notes = Vec::new();

    if let Some(provider) = &req.provider {
        if pc.quotas.get(provider) == Some(&QuotaState::Unknown) {
            notes.push(format!(
                "{} quota is unknown: permitted zero-price readiness check only, no budget assumed",
                provider
            ));
        }
    }

    Route {
        machine_id: pc.machine_id.clone(),
        alias: pc.alias.clone(),
        tool_versions,
        notes,
    }
}

fn retry_trigger(pcs: &[PcInventory], rejected: &[RejectedPc]) -> Option<String> {
    if rejected.is_empty() {
        return None;
    }

    let mut hints = Vec::new();

    for pc in pcs {
        if let Some(r) = rejected.iter().find(|r| r.machine_id == pc.machine_id) {
            if r.reasons.iter().any(|x| x.code == "stale") {
                hints.push(format!("{} heartbeat returns", pc.alias));
            }

            if r.reasons
                .iter()
                .any(|x| x.code == "conflicting_lease" || x.code == "capacity_full")
            {
                hints.push(format!("{} lease ends", pc.alias));
            }

            if r.reasons.iter().any(|x| x.code == "tool_missing") {
                hints.push(format!("{} gets the missing tool", pc.alias));
            }

            if r.reasons.iter().any(|x| x.code == "quota_exhausted") {
                hints.push(format!("{} allowance resets", pc.alias));
            }
        }
    }

    if hints.is_empty() {
        Some("when an eligible PC is available".into())
    } else {
        Some(hints.join(" or "))
    }
}

fn sorted_pcs<'a>(pcs: &'a [PcInventory]) -> Vec<&'a PcInventory> {
    let mut v: Vec<&PcInventory> = pcs.iter().collect();

    v.sort_by(|a, b| a.machine_id.cmp(&b.machine_id));

    v
}

fn best_for_one<'a>(
    req: &PlacementRequest,

    pcs: &[&'a PcInventory],

    active: &[Lease],

    now: i64,
) -> (Option<(&'a PcInventory, i64)>, Vec<RejectedPc>) {
    let mut best: Option<(&PcInventory, i64)> = None;

    let mut rejected = Vec::new();

    for pc in pcs {
        let reasons = check_pc(pc, req, active, now);

        if !reasons.is_empty() {
            rejected.push(RejectedPc {
                machine_id: pc.machine_id.clone(),
                alias: pc.alias.clone(),
                reasons,
            });

            continue;
        }

        let sc = score_pc(pc, req, active, now);

        match best {
            Some((_, b)) if b >= sc => {}

            _ => best = Some((pc, sc)),
        }
    }

    (best, rejected)
}

fn receipt_for(
    req: &PlacementRequest,

    chosen: Option<(&PcInventory, i64)>,

    rejected: Vec<RejectedPc>,

    all_pcs: &[PcInventory],

    now: i64,
) -> AuditReceipt {
    let chosen_route = chosen.map(|(pc, _)| route_for(pc, req));

    let next_retry = if chosen.is_some() {
        None
    } else {
        retry_trigger(all_pcs, &rejected)
    };

    AuditReceipt {
        request_id: req.request_id.clone(),

        chosen: chosen_route,

        rejected,

        next_retry,

        generated_at_ms: now,
    }
}

/// Dry-run batch planner: compares candidate assignments globally for up to

/// four requests, preferring the plan that keeps the most jobs running, then

/// the highest total soft score. Returns plans and receipts only.

pub fn plan_batch(
    requests: &[PlacementRequest],

    pcs: &[PcInventory],

    active: &[Lease],

    now: i64,
) -> BatchPlan {
    let sorted = sorted_pcs(pcs);

    let n = requests.len().min(MAX_BATCH);

    let reqs = &requests[..n];

    let active_now: Vec<Lease> = active
        .iter()
        .filter(|l| l.is_active(now))
        .cloned()
        .collect();

    // Precompute eligibility and score per (request, pc).

    let mut scores: Vec<Vec<Option<i64>>> = vec![vec![None; sorted.len()]; reqs.len()];

    for (ri, req) in reqs.iter().enumerate() {
        for (pi, pc) in sorted.iter().enumerate() {
            if check_pc(pc, req, &active_now, now).is_empty() {
                scores[ri][pi] = Some(score_pc(pc, req, &active_now, now));
            }
        }
    }

    let mut best: Option<(usize, i64, Vec<Option<usize>>)> = None;

    let mut cur: Vec<Option<usize>> = vec![None; reqs.len()];

    fn rec(
        ri: usize,

        reqs: &[PlacementRequest],

        sorted: &[&PcInventory],

        scores: &[Vec<Option<i64>>],

        active_now: &[Lease],

        now: i64,

        cur: &mut Vec<Option<usize>>,

        temp: &mut Vec<Lease>,

        best: &mut Option<(usize, i64, Vec<Option<usize>>)>,
    ) {
        if ri == reqs.len() {
            let assigned = cur.iter().filter(|x| x.is_some()).count();

            let total: i64 = cur
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.and_then(|pi| scores[i][pi]))
                .sum();

            let take = match best {
                None => true,

                Some((ba, bs, bv)) => {
                    assigned > *ba
                        || (assigned == *ba && (total > *bs || (total == *bs && cur < bv)))
                }
            };

            if take {
                *best = Some((assigned, total, cur.clone()));
            }

            return;
        }

        let req = &reqs[ri];

        for pi in 0..sorted.len() {
            if scores[ri][pi].is_none() {
                continue;
            }

            let pc = sorted[pi];

            // Re-check against temp leases so capacity and conflicts are real.

            let mut combined: Vec<Lease> = active_now.to_vec();

            combined.extend(temp.iter().cloned());

            if !check_pc(pc, req, &combined, now).is_empty() {
                continue;
            }

            let lease = Lease {
                job_id: format!("plan:{}", req.request_id),

                attempt_id: "plan".into(),

                request_id: req.request_id.clone(),

                owner_pc: pc.machine_id.clone(),

                project: req.project.clone(),

                work_class: req.work_class,

                base_revision: String::new(),

                generation: 0,

                granted_at_ms: now,

                expires_at_ms: now + LEASE_MS,

                state: LeaseState::Active,
            };

            temp.push(lease);

            cur[ri] = Some(pi);

            rec(
                ri + 1,
                reqs,
                sorted,
                scores,
                active_now,
                now,
                cur,
                temp,
                best,
            );

            cur[ri] = None;

            temp.pop();
        }

        cur[ri] = None;

        rec(
            ri + 1,
            reqs,
            sorted,
            scores,
            active_now,
            now,
            cur,
            temp,
            best,
        );
    }

    let mut temp = Vec::new();

    rec(
        0,
        reqs,
        &sorted,
        &scores,
        &active_now,
        now,
        &mut cur,
        &mut temp,
        &mut best,
    );

    let chosen = best.map(|b| b.2).unwrap_or_else(|| vec![None; reqs.len()]);

    let mut assignments = Vec::new();

    let mut receipts = Vec::new();

    let mut used: Vec<Lease> = active_now.clone();

    for (ri, req) in reqs.iter().enumerate() {
        match chosen[ri] {
            Some(pi) => {
                let pc = sorted[pi];

                let sc = scores[ri][pi].unwrap_or(0);

                let rejected: Vec<RejectedPc> = sorted
                    .iter()
                    .enumerate()
                    .filter(|(pj, _)| *pj != pi)
                    .map(|(_, other)| RejectedPc {
                        machine_id: other.machine_id.clone(),

                        alias: other.alias.clone(),

                        reasons: check_pc(other, req, &used, now),
                    })
                    .filter(|r| !r.reasons.is_empty())
                    .collect();

                assignments.push(Some(Assignment {
                    request_id: req.request_id.clone(),

                    machine_id: pc.machine_id.clone(),

                    alias: pc.alias.clone(),

                    work_class: req.work_class,

                    project: req.project.clone(),

                    score: sc,
                }));

                receipts.push(receipt_for(req, Some((pc, sc)), rejected, pcs, now));

                used.push(Lease {
                    job_id: format!("plan:{}", req.request_id),

                    attempt_id: "plan".into(),

                    request_id: req.request_id.clone(),

                    owner_pc: pc.machine_id.clone(),

                    project: req.project.clone(),

                    work_class: req.work_class,

                    base_revision: String::new(),

                    generation: 0,

                    granted_at_ms: now,

                    expires_at_ms: now + LEASE_MS,

                    state: LeaseState::Active,
                });
            }

            None => {
                let (_, rejected) = best_for_one(req, &sorted, &used, now);

                assignments.push(None);

                receipts.push(receipt_for(req, None, rejected, pcs, now));
            }
        }
    }

    BatchPlan {
        assignments,
        receipts,
        writes_enabled: false,
    }
}

/// Compare routes for one request without writing anything.

pub fn compare_routes(
    req: &PlacementRequest,

    pcs: &[PcInventory],

    active: &[Lease],

    now: i64,
) -> AuditReceipt {
    let plan = plan_batch(std::slice::from_ref(req), pcs, active, now);

    plan.receipts.into_iter().next().unwrap_or(AuditReceipt {
        request_id: req.request_id.clone(),

        chosen: None,

        rejected: Vec::new(),

        next_retry: Some("no PC inventory".into()),

        generated_at_ms: now,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

pub enum CompleteError {
    NotFound,

    NotActive,

    Expired,

    StaleAttempt,

    StaleGeneration,

    Frozen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

pub enum AcquireError {
    DuplicateRequest,

    Frozen,
}

/// Trusted coordinator book: serializes claims, keeps one lease per job,

/// bumps generation on every grant and refuses new writes while leadership

/// is frozen.

#[derive(Clone, Debug, Default)]

pub struct LeaseBook {
    pub leases: Vec<Lease>,

    pub next_generation: u64,

    pub frozen: bool,

    /// request_id -> job_id, so duplicate deliveries are folded.
    pub by_request: BTreeMap<String, String>,
}

impl LeaseBook {
    pub fn new() -> Self {
        LeaseBook::default()
    }

    pub fn active(&self, now: i64) -> Vec<Lease> {
        self.leases
            .iter()
            .filter(|l| l.is_active(now))
            .cloned()
            .collect()
    }

    /// Grant a lease for an assignment after re-running hard guards against

    /// the current book. A repeated request id is refused (fold, never run

    /// twice).

    pub fn acquire(
        &mut self,

        req: &PlacementRequest,

        assignment: &Assignment,

        base_revision: &str,

        now: i64,
    ) -> Result<Lease, AcquireError> {
        if self.frozen {
            return Err(AcquireError::Frozen);
        }

        if self.by_request.contains_key(&req.request_id) {
            return Err(AcquireError::DuplicateRequest);
        }

        self.next_generation += 1;

        let generation = self.next_generation;

        let lease = Lease {
            job_id: format!("job-{}", req.request_id),

            attempt_id: format!("try-{}-g{}", req.request_id, generation),

            request_id: req.request_id.clone(),

            owner_pc: assignment.machine_id.clone(),

            project: req.project.clone(),

            work_class: req.work_class,

            base_revision: base_revision.to_string(),

            generation,

            granted_at_ms: now,

            expires_at_ms: now + LEASE_MS,

            state: LeaseState::Active,
        };

        self.by_request
            .insert(req.request_id.clone(), lease.job_id.clone());

        self.leases.push(lease.clone());

        Ok(lease)
    }

    pub fn find_active(&self, lease_id: &str, now: i64) -> Option<&Lease> {
        self.leases
            .iter()
            .find(|l| l.job_id == lease_id && l.is_active(now))
    }

    /// Renew only on a valid heartbeat and only while the lease is active.

    pub fn renew(
        &mut self,

        lease_id: &str,

        attempt_id: &str,

        generation: u64,

        heartbeat_ok: bool,

        now: i64,
    ) -> Result<Lease, CompleteError> {
        let lease = self
            .leases
            .iter_mut()
            .find(|l| l.job_id == lease_id)
            .ok_or(CompleteError::NotFound)?;

        if lease.state != LeaseState::Active {
            return Err(CompleteError::NotActive);
        }

        if lease.expires_at_ms <= now {
            lease.state = LeaseState::Expired;

            return Err(CompleteError::Expired);
        }

        if lease.attempt_id != attempt_id || lease.generation != generation {
            return Err(CompleteError::StaleAttempt);
        }

        if !heartbeat_ok {
            return Err(CompleteError::StaleAttempt);
        }

        lease.expires_at_ms = now + LEASE_MS;

        Ok(lease.clone())
    }

    /// Accept a completion only from the current attempt and generation on an

    /// active lease. An expired lease with a late artifact is quarantined for

    /// review; without an artifact it is only expired. A repeated completion

    /// is refused.

    pub fn complete(
        &mut self,

        lease_id: &str,

        attempt_id: &str,

        generation: u64,

        revision: &str,

        late_artifact: Option<&str>,

        now: i64,
    ) -> Result<Lease, CompleteError> {
        let lease = self
            .leases
            .iter_mut()
            .find(|l| l.job_id == lease_id)
            .ok_or(CompleteError::NotFound)?;

        if lease.state == LeaseState::Expired {
            if let Some(_artifact) = late_artifact {
                lease.state = LeaseState::Quarantined;

                return Ok(lease.clone());
            }

            return Err(CompleteError::Expired);
        }

        if lease.state != LeaseState::Active {
            return Err(CompleteError::NotActive);
        }

        if lease.expires_at_ms <= now {
            lease.state = if late_artifact.is_some() {
                LeaseState::Quarantined
            } else {
                LeaseState::Expired
            };

            return Ok(lease.clone()).and_then(|l| {
                if l.state == LeaseState::Quarantined {
                    Ok(l)
                } else {
                    Err(CompleteError::Expired)
                }
            });
        }

        if lease.attempt_id != attempt_id {
            return Err(CompleteError::StaleAttempt);
        }

        if lease.generation != generation {
            return Err(CompleteError::StaleGeneration);
        }

        if lease.base_revision.is_empty() {
            lease.base_revision = revision.to_string();
        }

        lease.state = LeaseState::Completed;

        Ok(lease.clone())
    }

    /// Mark every active lease whose deadline passed as expired. Returns the

    /// leases that changed state.

    pub fn sweep_expired(&mut self, now: i64) -> Vec<Lease> {
        let mut out = Vec::new();

        for l in self.leases.iter_mut() {
            if l.state == LeaseState::Active && l.expires_at_ms <= now {
                l.state = LeaseState::Expired;

                out.push(l.clone());
            }
        }

        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]

pub struct LeaderClaim {
    pub machine_id: String,

    pub generation: u64,

    pub heartbeat_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]

pub enum Leadership {
    Single(String),

    None,

    /// Two machines claim leadership: freeze new conflicting writes until

    /// reconciled by a human or a higher generation.
    Frozen {
        claim_a: String,
        claim_b: String,
    },
}

/// Reconcile leadership claims. A stale claim is ignored. Two different

/// fresh claims freeze new conflicting writes.

pub fn reconcile_leaders(claims: &[LeaderClaim], now: i64) -> Leadership {
    let fresh: Vec<&LeaderClaim> = claims
        .iter()
        .filter(|c| now - c.heartbeat_ms <= HEARTBEAT_FRESH_MS)
        .collect();

    if fresh.is_empty() {
        return Leadership::None;
    }

    let top_gen = fresh.iter().map(|c| c.generation).max().unwrap_or(0);

    let top: Vec<&&LeaderClaim> = fresh.iter().filter(|c| c.generation == top_gen).collect();

    let first = top[0].machine_id.clone();

    if top.iter().any(|c| c.machine_id != first) {
        let other = top
            .iter()
            .find(|c| c.machine_id != first)
            .map(|c| c.machine_id.clone())
            .unwrap_or_default();

        return Leadership::Frozen {
            claim_a: first,
            claim_b: other,
        };
    }

    Leadership::Single(first)
}

/// Moving ownership of a project requires every precondition. No silent

/// rehoming and no shared dirty tree.

#[derive(Clone, Debug, PartialEq, Eq)]

pub struct HandoffInput {
    pub from_pc: String,

    pub to_pc: String,

    pub project: String,

    pub snapshot_verified: bool,

    pub writers_drained: bool,

    pub approved: bool,

    pub destination_verified: bool,

    pub old_binding_recoverable: bool,

    pub new_owner_eligible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]

pub struct HandoffPlan {
    pub from_pc: String,

    pub to_pc: String,

    pub project: String,

    pub steps: Vec<String>,

    pub rollback: String,
}

/// Check a handoff. Every missing precondition is reported; the plan exists

/// only when the list is empty.

pub fn plan_handoff(input: &HandoffInput) -> Result<HandoffPlan, Vec<Rejection>> {
    let mut out = Vec::new();

    if !input.snapshot_verified {
        out.push(Rejection::new(
            "snapshot",
            "verified snapshot of the project is missing",
        ));
    }

    if !input.writers_drained {
        out.push(Rejection::new("writers", "writers are not drained"));
    }

    if !input.approved {
        out.push(Rejection::new(
            "approval",
            "explicit approval for the move is missing",
        ));
    }

    if !input.destination_verified {
        out.push(Rejection::new(
            "destination",
            "destination PC is not verified",
        ));
    }

    if !input.old_binding_recoverable {
        out.push(Rejection::new("rollback", "old binding is not recoverable"));
    }

    if !input.new_owner_eligible {
        out.push(Rejection::new(
            "eligible",
            "destination PC is not eligible for this work",
        ));
    }

    if !out.is_empty() {
        return Err(out);
    }

    Ok(HandoffPlan {
        from_pc: input.from_pc.clone(),

        to_pc: input.to_pc.clone(),

        project: input.project.clone(),

        steps: vec![
            format!("drain writers on {}", input.from_pc),
            format!("write verified snapshot of {}", input.project),
            format!("verify {} can open the snapshot", input.to_pc),
            format!("switch home binding {} -> {}", input.from_pc, input.to_pc),
            "renew lease at the next generation on the new home".into(),
        ],

        rollback: format!(
            "restore the old {} binding and keep the snapshot for review",
            input.from_pc
        ),
    })
}

/// Apply a dry-run batch plan: re-runs every hard guard against the live

/// book, then acquires leases for every chosen assignment. All-or-nothing:

/// if one chosen PC no longer passes, nothing is written.

pub fn apply_plan(
    requests: &[PlacementRequest],

    plan: &BatchPlan,

    pcs: &[PcInventory],

    book: &mut LeaseBook,

    now: i64,
) -> Result<Vec<Lease>, String> {
    if book.frozen {
        return Err("leadership is frozen: reconcile two leader claims first".into());
    }

    if plan.assignments.len() != requests.len() {
        return Err("request count changed after planning".into());
    }
    let mut staged = book.clone();

    let mut granted = Vec::new();

    for (i, assignment) in plan.assignments.iter().enumerate() {
        let Some(a) = assignment else { continue };

        let req = requests
            .get(i)
            .ok_or_else(|| format!("plan assignment {} has no request", a.request_id))?;

        let pc = pcs
            .iter()
            .find(|p| p.machine_id == a.machine_id)
            .ok_or_else(|| format!("PC {} is not in inventory", a.machine_id))?;

        if req.request_id != a.request_id
            || req.project != a.project
            || req.work_class != a.work_class
        {
            return Err("request changed after planning".into());
        }
        let combined = staged.active(now);
        let reasons = check_pc(pc, req, &combined, now);

        if !reasons.is_empty() {
            return Err(format!(
                "{} is no longer eligible: {}",
                a.alias,
                reasons
                    .iter()
                    .map(|r| r.code.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }

        let lease = staged
            .acquire(req, a, "", now)
            .map_err(|e| format!("acquire failed for {}: {:?}", req.request_id, e))?;

        granted.push(lease);
    }

    *book = staged;
    Ok(granted)
}

// ---------------------------------------------------------------------------

// Adapters to existing folder and worker-queue records.

// ---------------------------------------------------------------------------

/// Stable project id for an existing folder. Uses `folder::root_key` so a

/// matching folder basename elsewhere is not enough (§3).

pub fn project_id_for_directory(dir: &crate::folder::Directory) -> String {
    crate::folder::root_key(&dir.root.to_string_lossy())
}

/// Turn a queued worker job into a placement request. The job id is the

/// stable request id, so a redelivered job folds into one lease.

pub fn request_from_worker_job(
    job: &crate::worker_queue::WorkerJob,

    project: Option<&str>,
) -> PlacementRequest {
    PlacementRequest {
        request_id: job.id.clone(),

        project: project.map(|s| s.to_string()),

        home_pc: None,

        work_class: WorkClass::Build,

        required_tools: Vec::new(),

        provider: Some(job.target.clone()).filter(|t| t != "heavy" && t != "support"),

        paid_route: false,

        human_only_start: false,

        authorized: true,

        urgent_pin_pc: None,

        estimated_minutes: 10,
    }
}

#[cfg(test)]

mod tests {

    use super::*;

    const T0: i64 = 1_800_000_000_000;

    fn tool(id: &str, version: &str, state: ToolState) -> ToolInstall {
        ToolInstall {
            id: id.into(),
            version: Some(version.into()),
            capabilities: vec![],
            state,
        }
    }

    fn pc(id: &str, os: &str, tools: Vec<ToolInstall>) -> PcInventory {
        PcInventory {
            machine_id: id.into(),

            alias: id.to_uppercase(),

            os: os.into(),

            arch: "x86_64".into(),

            trusted: true,

            last_heartbeat_ms: T0,

            allowed_work: vec![
                WorkClass::Build,
                WorkClass::Review,
                WorkClass::Test,
                WorkClass::Evidence,
                WorkClass::Docs,
            ],

            capacity: 1,

            tools,

            project_access: vec!["p1".into(), "p2".into(), "p3".into()],

            quotas: BTreeMap::new(),

            policy_revision: 1,

            active_projects: vec![],

            warm_cache: vec![],

            priority_rank: 1,
        }
    }

    /// §3 example inventory: A has Node, B has Python, C has Rust.

    fn abc() -> Vec<PcInventory> {
        vec![
            pc(
                "a",
                "windows",
                vec![
                    tool("node", "22.11.0", ToolState::Preferred),
                    tool("python", "3.12.1", ToolState::Forbidden),
                    tool("rust", "1.80.0", ToolState::Missing),
                ],
            ),
            pc(
                "b",
                "windows",
                vec![
                    tool("node", "20.0.0", ToolState::Missing),
                    tool("python", "3.12.1", ToolState::Preferred),
                    tool("rust", "1.80.0", ToolState::Missing),
                ],
            ),
            pc(
                "c",
                "linux",
                vec![
                    tool("node", "22.11.0", ToolState::Unknown),
                    tool("python", "3.11.0", ToolState::Missing),
                    tool("rust", "1.80.0", ToolState::Preferred),
                ],
            ),
        ]
    }

    #[test]

    fn tool_specialization_reserves_a_for_build_and_allows_review_elsewhere() {
        let pcs = abc();

        let mut build = PlacementRequest::build("j-build", Some("p1"), &["node"]);

        build.home_pc = Some("a".into());

        let receipt = compare_routes(&build, &pcs, &[], T0);

        assert_eq!(receipt.chosen.as_ref().unwrap().machine_id, "a");

        let b = receipt
            .rejected
            .iter()
            .find(|r| r.machine_id == "b")
            .unwrap();

        assert!(b.reasons.iter().any(|r| r.code == "tool_missing"));

        let c = receipt
            .rejected
            .iter()
            .find(|r| r.machine_id == "c")
            .unwrap();

        assert!(c.reasons.iter().any(|r| r.code == "tool_unknown"));

        // Reserve A with the build lease, then review is language-neutral.

        let mut book = LeaseBook::new();

        let plan = plan_batch(std::slice::from_ref(&build), &pcs, &[], T0);

        let lease = apply_plan(std::slice::from_ref(&build), &plan, &pcs, &mut book, T0).unwrap();

        assert_eq!(lease[0].owner_pc, "a");

        let mut review = PlacementRequest::build("j-review", Some("p1"), &[]);

        review.work_class = WorkClass::Review;

        review.home_pc = Some("a".into());

        let active = book.active(T0);

        let rreceipt = compare_routes(&review, &pcs, &active, T0);

        let chosen = rreceipt.chosen.as_ref().unwrap();

        assert!(
            chosen.machine_id == "b" || chosen.machine_id == "c",
            "review goes to B or C, not A"
        );

        assert_ne!(chosen.machine_id, "a");

        let a_rej = rreceipt
            .rejected
            .iter()
            .find(|r| r.machine_id == "a")
            .unwrap();

        assert!(a_rej.reasons.iter().any(|r| r.code == "capacity_full"));
    }

    #[test]

    fn a_disappears_never_installs_node_elsewhere_and_explains_the_unblock() {
        let mut pcs = abc();

        pcs[0].last_heartbeat_ms = T0 - HEARTBEAT_FRESH_MS - 1;

        let build = PlacementRequest::build("j-build", Some("p0"), &["node"]);

        let receipt = compare_routes(&build, &pcs, &[], T0);

        assert!(receipt.chosen.is_none());

        let a = receipt
            .rejected
            .iter()
            .find(|r| r.machine_id == "a")
            .unwrap();

        assert!(a.reasons.iter().any(|r| r.code == "stale"));

        let b = receipt
            .rejected
            .iter()
            .find(|r| r.machine_id == "b")
            .unwrap();

        assert!(b.reasons.iter().any(|r| r.code == "tool_missing"));

        let text = receipt.to_text();

        assert!(text.contains("no eligible PC"));

        assert!(
            text.contains("A heartbeat returns"),
            "receipt names the retry trigger: {}",
            text
        );

        assert_eq!(
            pcs[1].tools.iter().find(|t| t.id == "node").unwrap().state,
            ToolState::Missing
        );
    }

    #[test]

    fn duplicate_request_delivery_and_repeated_completion_are_folded() {
        let pcs = abc();

        let req = PlacementRequest::build("req-1", Some("p1"), &["node"]);

        let mut book = LeaseBook::new();

        let plan = plan_batch(std::slice::from_ref(&req), &pcs, &[], T0);

        let granted = apply_plan(std::slice::from_ref(&req), &plan, &pcs, &mut book, T0).unwrap();

        let lease = &granted[0];

        let again = book.acquire(&req, &plan.assignments[0].clone().unwrap(), "", T0);

        assert_eq!(again.unwrap_err(), AcquireError::DuplicateRequest);

        let done = book
            .complete(
                &lease.job_id,
                &lease.attempt_id,
                lease.generation,
                "abc123",
                None,
                T0 + 1000,
            )
            .unwrap();

        assert_eq!(done.state, LeaseState::Completed);

        let twice = book.complete(
            &lease.job_id,
            &lease.attempt_id,
            lease.generation,
            "abc123",
            None,
            T0 + 2000,
        );

        assert_eq!(twice.unwrap_err(), CompleteError::NotActive);

        assert_eq!(book.leases.len(), 1);
    }

    #[test]

    fn stale_completion_is_rejected_and_late_artifact_is_quarantined() {
        let mut book = LeaseBook::new();

        let req = PlacementRequest::build("req-1", Some("p1"), &[]);

        let assignment = Assignment {
            request_id: "req-1".into(),

            machine_id: "a".into(),

            alias: "A".into(),

            work_class: WorkClass::Build,

            project: Some("p1".into()),

            score: 1,
        };

        let lease = book.acquire(&req, &assignment, "base-1", T0).unwrap();

        // Expire by time: completion without artifact is refused.

        let late = book.complete(
            &lease.job_id,
            &lease.attempt_id,
            lease.generation,
            "r2",
            None,
            T0 + LEASE_MS,
        );

        assert_eq!(late.unwrap_err(), CompleteError::Expired);

        // The artifact exists after expiry: quarantine for review, never accept.

        let q = book
            .complete(
                &lease.job_id,
                &lease.attempt_id,
                lease.generation,
                "r2",
                Some("late.patch"),
                T0 + LEASE_MS + 1,
            )
            .unwrap();

        assert_eq!(q.state, LeaseState::Quarantined);

        assert!(book.active(T0 + LEASE_MS + 2).is_empty());
    }

    #[test]

    fn renewal_needs_valid_heartbeat_and_current_attempt() {
        let mut book = LeaseBook::new();

        let req = PlacementRequest::build("req-1", Some("p1"), &[]);

        let assignment = Assignment {
            request_id: "req-1".into(),

            machine_id: "a".into(),

            alias: "A".into(),

            work_class: WorkClass::Build,

            project: Some("p1".into()),

            score: 1,
        };

        let lease = book.acquire(&req, &assignment, "base-1", T0).unwrap();

        assert_eq!(
            book.renew(
                &lease.job_id,
                &lease.attempt_id,
                lease.generation,
                false,
                T0 + 1000
            )
            .unwrap_err(),
            CompleteError::StaleAttempt
        );

        let renewed = book
            .renew(
                &lease.job_id,
                &lease.attempt_id,
                lease.generation,
                true,
                T0 + 1000,
            )
            .unwrap();

        assert_eq!(renewed.expires_at_ms, T0 + 1000 + LEASE_MS);

        assert_eq!(
            book.renew(
                &lease.job_id,
                "other-attempt",
                lease.generation,
                true,
                T0 + 2000
            )
            .unwrap_err(),
            CompleteError::StaleAttempt
        );
    }

    #[test]

    fn generation_is_monotonic_and_old_attempt_is_rejected() {
        let mut book = LeaseBook::new();

        let req1 = PlacementRequest::build("req-1", Some("p1"), &[]);

        let req2 = PlacementRequest::build("req-2", Some("p2"), &[]);

        let a1 = Assignment {
            request_id: "req-1".into(),

            machine_id: "a".into(),

            alias: "A".into(),

            work_class: WorkClass::Build,

            project: Some("p1".into()),

            score: 1,
        };

        let a2 = Assignment {
            request_id: "req-2".into(),
            ..a1.clone()
        };

        let l1 = book.acquire(&req1, &a1, "base", T0).unwrap();

        let l2 = book.acquire(&req2, &a2, "base", T0).unwrap();

        assert_eq!(l1.generation, 1);

        assert_eq!(l2.generation, 2);

        // Expire l1, reassign p1 at generation 3, then the old attempt 1 fails.

        let swept = book.sweep_expired(T0 + LEASE_MS + 1);

        assert_eq!(swept.len(), 2);

        let req3 = PlacementRequest::build("req-3", Some("p1"), &[]);

        let a3 = Assignment {
            request_id: "req-3".into(),
            ..a1.clone()
        };

        let l3 = book.acquire(&req3, &a3, "base", T0 + LEASE_MS + 2).unwrap();

        assert_eq!(l3.generation, 3);

        let late = book.complete(
            &l1.job_id,
            &l1.attempt_id,
            l1.generation,
            "r",
            Some("late"),
            T0 + LEASE_MS + 3,
        );

        assert_eq!(late.unwrap().state, LeaseState::Quarantined);

        let old = book.complete(
            &l3.job_id,
            &l1.attempt_id,
            l1.generation,
            "r",
            None,
            T0 + LEASE_MS + 4,
        );

        assert_eq!(old.unwrap_err(), CompleteError::StaleAttempt);
    }

    #[test]

    fn write_conflicts_with_write_but_read_is_allowed_on_another_pc() {
        let pcs = abc();

        let build = PlacementRequest::build("j1", Some("p1"), &["node"]);

        let mut book = LeaseBook::new();

        let plan = plan_batch(std::slice::from_ref(&build), &pcs, &[], T0);

        let granted = apply_plan(std::slice::from_ref(&build), &plan, &pcs, &mut book, T0).unwrap();

        let active = book.active(T0);

        // Another write on p1 conflicts even though C is free.

        let mut write = PlacementRequest::build("j2", Some("p1"), &[]);

        write.home_pc = None;

        let receipt = compare_routes(&write, &pcs, &active, T0);

        assert!(
            receipt.chosen.is_none(),
            "two conflicting writers must never be granted"
        );

        assert!(receipt.rejected.iter().all(|r| {
            r.reasons
                .iter()
                .any(|x| x.code == "conflicting_lease" || x.code == "capacity_full")
        }));

        // A read on p1 is allowed elsewhere.

        let mut read = PlacementRequest::build("j3", Some("p1"), &[]);

        read.work_class = WorkClass::Review;

        let r = compare_routes(&read, &pcs, &active, T0);

        assert!(r.chosen.is_some());

        assert_eq!(granted[0].owner_pc, "a");
    }

    #[test]

    fn two_leaders_freeze_new_conflicting_writes_until_reconciled() {
        let claims = vec![
            LeaderClaim {
                machine_id: "a".into(),
                generation: 5,
                heartbeat_ms: T0,
            },
            LeaderClaim {
                machine_id: "b".into(),
                generation: 5,
                heartbeat_ms: T0 - 1000,
            },
        ];

        assert_eq!(
            reconcile_leaders(&claims, T0),
            Leadership::Frozen {
                claim_a: "a".into(),
                claim_b: "b".into()
            }
        );

        // A higher generation wins.

        let claims = vec![
            LeaderClaim {
                machine_id: "a".into(),
                generation: 5,
                heartbeat_ms: T0,
            },
            LeaderClaim {
                machine_id: "b".into(),
                generation: 6,
                heartbeat_ms: T0,
            },
        ];

        assert_eq!(
            reconcile_leaders(&claims, T0),
            Leadership::Single("b".into())
        );

        // A stale claim is ignored.

        let claims = vec![
            LeaderClaim {
                machine_id: "a".into(),
                generation: 5,
                heartbeat_ms: T0,
            },
            LeaderClaim {
                machine_id: "b".into(),
                generation: 5,
                heartbeat_ms: T0 - HEARTBEAT_FRESH_MS - 1,
            },
        ];

        assert_eq!(
            reconcile_leaders(&claims, T0),
            Leadership::Single("a".into())
        );

        // While frozen, the book refuses new writes.

        let mut book = LeaseBook::new();

        book.frozen = true;

        let req = PlacementRequest::build("req-1", Some("p1"), &[]);

        let assignment = Assignment {
            request_id: "req-1".into(),

            machine_id: "a".into(),

            alias: "A".into(),

            work_class: WorkClass::Build,

            project: Some("p1".into()),

            score: 1,
        };

        assert_eq!(
            book.acquire(&req, &assignment, "base", T0).unwrap_err(),
            AcquireError::Frozen
        );
    }

    #[test]

    fn existing_project_stays_at_home_for_writes_only() {
        let pcs = abc();

        let mut build = PlacementRequest::build("j1", Some("p1"), &["node"]);

        build.home_pc = Some("a".into());

        // Even if B were allowed Node, it cannot write p1 without an approved move.

        let mut pcs2 = pcs.clone();

        pcs2[1].tools[0] = tool("node", "22.11.0", ToolState::Preferred);

        let receipt = compare_routes(&build, &pcs2, &[], T0);

        let b = receipt
            .rejected
            .iter()
            .find(|r| r.machine_id == "b")
            .unwrap();

        assert!(b.reasons.iter().any(|r| r.code == "not_project_home"));

        // Review on B or C is allowed against an immutable revision, even

        // while A holds the build lease.

        let mut book = LeaseBook::new();

        let plan = plan_batch(std::slice::from_ref(&build), &pcs, &[], T0);

        apply_plan(std::slice::from_ref(&build), &plan, &pcs, &mut book, T0).unwrap();

        let mut review = PlacementRequest::build("j2", Some("p1"), &[]);

        review.work_class = WorkClass::Review;

        review.home_pc = Some("a".into());

        let r = compare_routes(&review, &pcs, &book.active(T0), T0);

        let chosen = r.chosen.as_ref().unwrap();

        assert!(chosen.machine_id == "b" || chosen.machine_id == "c");

        assert!(
            !r.rejected
                .iter()
                .any(|x| x.reasons.iter().any(|y| y.code == "not_project_home"))
        );
    }

    #[test]

    fn quota_rules_unknown_is_readiness_only_and_exhausted_is_rejected() {
        let mut pcs = abc();

        let mut req = PlacementRequest::build("j1", Some("p1"), &["node"]);

        req.provider = Some("freebuff".into());

        // Unknown: allowed, with a readiness-only note and no budget assumption.

        pcs[0].quotas.insert("freebuff".into(), QuotaState::Unknown);

        let r = compare_routes(&req, &pcs, &[], T0);

        assert_eq!(r.chosen.as_ref().unwrap().machine_id, "a");

        assert!(
            r.chosen
                .as_ref()
                .unwrap()
                .notes
                .iter()
                .any(|n| n.contains("zero-price readiness check"))
        );

        // Exhausted: rejected.

        pcs[0]
            .quotas
            .insert("freebuff".into(), QuotaState::Exhausted);

        let r = compare_routes(&req, &pcs, &[], T0);

        assert!(r.chosen.is_none());

        let a = r.rejected.iter().find(|x| x.machine_id == "a").unwrap();

        assert!(a.reasons.iter().any(|x| x.code == "quota_exhausted"));

        // Paid route: rejected even when quota is available.

        pcs[0].quotas.insert(
            "freebuff".into(),
            QuotaState::Available { units_left: 100.0 },
        );

        req.paid_route = true;

        let r = compare_routes(&req, &pcs, &[], T0);

        assert!(r.chosen.is_none());

        assert!(
            r.rejected
                .iter()
                .all(|x| x.reasons.iter().any(|y| y.code == "paid_route"))
        );

        // PaidOnly: rejected.

        req.paid_route = false;

        pcs[0]
            .quotas
            .insert("freebuff".into(), QuotaState::PaidOnly);

        let r = compare_routes(&req, &pcs, &[], T0);

        assert!(r.chosen.is_none());
    }

    #[test]

    fn human_only_start_untrusted_and_unauthorized_are_hard_guards() {
        let pcs = abc();

        let mut req = PlacementRequest::build("j1", Some("p1"), &[]);

        req.human_only_start = true;

        let r = compare_routes(&req, &pcs, &[], T0);

        assert!(r.chosen.is_none());

        assert!(
            r.rejected
                .iter()
                .all(|x| x.reasons.iter().any(|y| y.code == "human_only_start"))
        );

        req.human_only_start = false;

        req.authorized = false;

        let r = compare_routes(&req, &pcs, &[], T0);

        assert!(r.chosen.is_none());

        assert!(
            r.rejected
                .iter()
                .all(|x| x.reasons.iter().any(|y| y.code == "not_authorized"))
        );

        req.authorized = true;

        let mut pcs = pcs;

        pcs[1].trusted = false;

        let r = compare_routes(&req, &pcs, &[], T0);

        assert_ne!(r.chosen.as_ref().unwrap().machine_id, "b");
    }

    #[test]

    fn urgent_pin_overrides_soft_ranking_only() {
        let pcs = vec![
            pc(
                "a",
                "windows",
                vec![tool("node", "22.0", ToolState::Preferred)],
            ),
            pc(
                "b",
                "windows",
                vec![tool("node", "22.0", ToolState::Preferred)],
            ),
        ];

        let mut req = PlacementRequest::build("j1", Some("p1"), &["node"]);

        let base = compare_routes(&req, &pcs, &[], T0);

        let default_pc = base.chosen.as_ref().unwrap().machine_id.clone();

        req.urgent_pin_pc = Some(if default_pc == "a" {
            "b".into()
        } else {
            "a".into()
        });

        let pinned = compare_routes(&req, &pcs, &[], T0);

        assert_ne!(pinned.chosen.as_ref().unwrap().machine_id, default_pc);

        // The pin never overrides a hard guard: an untrusted pinned PC is rejected.

        let pin_id = req.urgent_pin_pc.clone().unwrap();

        let mut pcs = pcs;

        for p in pcs.iter_mut() {
            if p.machine_id == pin_id {
                p.trusted = false;
            }
        }

        let r = compare_routes(&req, &pcs, &[], T0);

        // The pinned PC is refused; the other eligible PC still takes the job.

        assert_eq!(
            r.chosen.as_ref().unwrap().machine_id,
            if pin_id == "a" { "b" } else { "a" }
        );

        assert!(
            r.rejected
                .iter()
                .any(|x| x.machine_id == pin_id && x.reasons.iter().any(|y| y.code == "untrusted"))
        );
    }

    #[test]

    fn batch_plan_keeps_most_jobs_running_across_up_to_four_workers() {
        let pcs = abc();

        let node = PlacementRequest::build("j1", Some("p1"), &["node"]);

        let python = PlacementRequest::build("j2", Some("p2"), &["python"]);

        let rust = PlacementRequest::build("j3", Some("p3"), &["rust"]);

        let plan = plan_batch(&[node.clone(), python.clone(), rust.clone()], &pcs, &[], T0);

        assert!(!plan.writes_enabled, "dry-run plan never enables writes");

        let chosen: Vec<&str> = plan
            .assignments
            .iter()
            .map(|a| a.as_ref().unwrap().machine_id.as_str())
            .collect();

        assert_eq!(chosen, vec!["a", "b", "c"]);

        assert_eq!(plan.receipts.len(), 3);

        assert!(plan.receipts.iter().all(|r| r.chosen.is_some()));
    }

    #[test]

    fn invalid_second_assignment_leaves_no_partial_lease() {
        let pcs = abc();
        let req = PlacementRequest::build("j1", Some("p1"), &["node"]);
        let mut plan = plan_batch(std::slice::from_ref(&req), &pcs, &[], T0);
        let mut second = plan.assignments[0].clone().unwrap();
        second.request_id = "j2".into();
        plan.assignments.push(Some(second));
        let mut book = LeaseBook::new();
        let mut other = req.clone();
        other.request_id = "j2".into();
        assert!(apply_plan(&[req.clone(), other], &plan, &pcs, &mut book, T0).is_err());
        assert!(book.leases.is_empty() && book.by_request.is_empty());
        assert_eq!(book.next_generation, 0);
        plan.assignments.remove(0);
        assert!(apply_plan(&[req], &plan, &pcs, &mut book, T0).is_err());
    }

    #[test]
    fn dry_run_does_not_mutate_and_apply_rechecks_hard_guards() {
        let pcs = abc();

        let req = PlacementRequest::build("j1", Some("p1"), &["node"]);

        let mut book = LeaseBook::new();

        let receipt = compare_routes(&req, &pcs, &[], T0);

        assert!(receipt.chosen.is_some());

        assert!(book.leases.is_empty());

        let plan = plan_batch(std::slice::from_ref(&req), &pcs, &[], T0);

        let leases = apply_plan(std::slice::from_ref(&req), &plan, &pcs, &mut book, T0).unwrap();

        assert_eq!(leases.len(), 1);

        // Second delivery of the same request is refused.

        let retry = apply_plan(std::slice::from_ref(&req), &plan, &pcs, &mut book, T0);

        assert!(retry.is_err());

        assert_eq!(book.leases.len(), 1);

        // A PC that went stale between plan and apply cannot be used.

        let req2 = PlacementRequest::build("j2", Some("p2"), &["python"]);

        let plan2 = plan_batch(std::slice::from_ref(&req2), &pcs, &book.active(T0), T0);

        let mut stale = pcs.clone();

        stale[1].last_heartbeat_ms = T0 - HEARTBEAT_FRESH_MS - 1;

        let err =
            apply_plan(std::slice::from_ref(&req2), &plan2, &stale, &mut book, T0).unwrap_err();

        assert!(err.contains("no longer eligible"), "{}", err);

        assert!(book.by_request.get("j2").is_none());
    }

    #[test]

    fn handoff_needs_every_precondition() {
        let good = HandoffInput {
            from_pc: "a".into(),

            to_pc: "b".into(),

            project: "p1".into(),

            snapshot_verified: true,

            writers_drained: true,

            approved: true,

            destination_verified: true,

            old_binding_recoverable: true,

            new_owner_eligible: true,
        };

        let plan = plan_handoff(&good).unwrap();

        assert_eq!(plan.to_pc, "b");

        assert!(plan.rollback.contains("restore the old a binding"));

        for missing in [
            "snapshot_verified",
            "writers_drained",
            "approved",
            "destination_verified",
            "old_binding_recoverable",
            "new_owner_eligible",
        ] {
            let mut bad = good.clone();

            match missing {
                "snapshot_verified" => bad.snapshot_verified = false,

                "writers_drained" => bad.writers_drained = false,

                "approved" => bad.approved = false,

                "destination_verified" => bad.destination_verified = false,

                "old_binding_recoverable" => bad.old_binding_recoverable = false,

                _ => bad.new_owner_eligible = false,
            }

            let reasons = plan_handoff(&bad).unwrap_err();

            assert_eq!(reasons.len(), 1, "{} -> {:?}", missing, reasons);

            assert_eq!(
                reasons[0].code,
                match missing {
                    "snapshot_verified" => "snapshot",

                    "writers_drained" => "writers",

                    "approved" => "approval",

                    "destination_verified" => "destination",

                    "old_binding_recoverable" => "rollback",

                    _ => "eligible",
                }
            );
        }

        let mut none = good;

        none.approved = false;

        none.writers_drained = false;

        assert_eq!(plan_handoff(&none).unwrap_err().len(), 2);
    }

    #[test]

    fn adapters_use_stable_folder_key_and_worker_job_id() {
        let dir = crate::folder::Directory {
            root: std::path::PathBuf::from("C:/projects/demo"),

            name: "demo".into(),
        };

        let id1 = project_id_for_directory(&dir);

        let id2 = project_id_for_directory(&crate::folder::Directory {
            root: std::path::PathBuf::from("C:/projects/demo/"),

            name: "renamed".into(),
        });

        assert_eq!(id1, id2, "folder identity wins over the basename");

        assert_eq!(id1, crate::folder::root_key("C:/projects/demo"));

        let job = crate::worker_queue::WorkerJob {
            id: "job-42".into(),

            target: "kilo".into(),

            text: "build".into(),

            created_at: T0,

            status: "pending".into(),

            slot: None,

            note: String::new(),

            updated_at: T0,
        };

        let req = request_from_worker_job(&job, Some(&id1));

        assert_eq!(req.request_id, "job-42");

        assert_eq!(req.project.as_deref(), Some(id1.as_str()));

        assert_eq!(req.provider.as_deref(), Some("kilo"));

        assert_eq!(req.work_class, WorkClass::Build);
    }

    #[test]

    fn version_compare_is_numeric_and_tolerates_prefixes() {
        assert!(version_at_least("22.11.0", "22.9.0"));

        assert!(version_at_least("v1.2.3", "1.2.3"));

        assert!(version_at_least("1.2", "1.2.0"));

        assert!(!version_at_least("1.9.9", "1.10.0"));

        assert!(!version_at_least("21.0.0", "22.0.0"));

        assert!(version_at_least("anything", ""));
    }

    #[test]

    fn receipt_text_lists_route_tools_rejections_and_retry() {
        let pcs = abc();

        let req = PlacementRequest::build("j1", Some("p1"), &["node"]);

        let receipt = compare_routes(&req, &pcs, &[], T0);

        let text = receipt.to_text();

        assert!(text.contains("j1 -> A (a)"));

        assert!(text.contains("tool node 22.11.0"));

        assert!(text.contains("rejected B: tool_missing"));

        assert!(text.contains("rejected C: tool_unknown"));

        assert!(!text.contains("next retry"));
    }
}
