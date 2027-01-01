//! BUFFDECK-FINISH wave E2: capture contract, evidence manifest, validation
//! and recovery (§7.1–§7.3, §7.9). Pure data layer; no review UI, no model
//! calls, no network. Files are written only by `write_manifest_atomic` under
//! a caller-given evidence root, never over an existing complete manifest.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const MANIFEST_VERSION: u32 = 1;
/// Largest single artifact accepted (bytes).
pub const MAX_ARTIFACT_BYTES: u64 = 20 * 1024 * 1024;
/// Completion marker written after the manifest and artifacts are final.
pub const COMPLETE_MARKER: &str = ".complete";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofType {
    ImagePair,
    Code,
    Cli,
    Data,
    Media,
    LivePreview,
    Mixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Draft,
    Capturing,
    ReadyForReview,
    ChangesRequested,
    Accepted,
    Superseded,
    Reverted,
    CaptureFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactionStatus {
    Pending,
    Redacted,
    NoSecrets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Before,
    After,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Image,
    Text,
    Diff,
    Log,
    Data,
    Audio,
    Video,
}

/// Set before any modification. Missing baseline stays `None` (missing), it
/// is never invented.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureContract {
    pub ticket_id: String,
    pub goal: String,
    #[serde(default)]
    pub exclusions: Vec<String>,
    #[serde(default)]
    pub acceptance_checklist: Vec<String>,
    #[serde(default)]
    pub baseline_revision: Option<String>,
    #[serde(default)]
    pub required_scenarios: Vec<String>,
    #[serde(default)]
    pub target_os: Vec<String>,
    #[serde(default)]
    pub viewports: Vec<(u32, u32)>,
    pub proof_type: ProofType,
    pub approver: String,
    pub created_at_ms: i64,
}

/// Deterministic capture environment recorded in the manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    pub os: String,
    pub locale: String,
    pub timezone: String,
    pub font: String,
    pub scale_pct: u32,
    pub viewport: (u32, u32),
    pub scroll_anchor: String,
    pub theme: String,
    pub reduced_motion: bool,
    #[serde(default)]
    pub sample_data_label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    pub id: String,
    pub scenario_id: String,
    pub side: Side,
    /// Relative path under the evidence root. No traversal, no absolute path.
    pub relative_path: String,
    pub bytes: u64,
    /// Lowercase hex SHA-256 of the artifact bytes.
    pub sha256: String,
    pub kind: ArtifactKind,
    pub redacted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSummary {
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub exit_status: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub manifest_version: u32,
    pub project_id: String,
    pub ticket_id: String,
    pub run_id: String,
    pub attempt_id: String,
    pub owner: String,
    pub source_revision: String,
    pub candidate_revision: String,
    pub environment: Environment,
    #[serde(default)]
    pub scenario_ids: Vec<String>,
    pub captured_at_ms: i64,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    pub redaction_status: RedactionStatus,
    #[serde(default)]
    pub commands: Vec<CommandSummary>,
    #[serde(default)]
    pub exit_status: Option<i32>,
    #[serde(default)]
    pub changed_files: Vec<String>,
    #[serde(default)]
    pub limitations: Vec<String>,
    #[serde(default)]
    pub rollback_ref: Option<String>,
    pub review_status: ReviewStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub code: String,
    pub detail: String,
}

impl Problem {
    pub fn new(code: &str, detail: impl Into<String>) -> Self {
        Problem {
            code: code.to_string(),
            detail: detail.into(),
        }
    }
}

// ---------------------------------------------------------------------------
/// Lowercase hex SHA-256 of the artifact bytes.
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn is_executable_extension(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    matches!(
        ext,
        "exe"
            | "dll"
            | "bat"
            | "cmd"
            | "com"
            | "msi"
            | "scr"
            | "ps1"
            | "psm1"
            | "sh"
            | "bash"
            | "vbs"
            | "vbe"
            | "js"
            | "mjs"
            | "jar"
            | "lnk"
            | "reg"
            | "so"
            | "elf"
    )
}

/// Path guard: relative, no parent traversal, no root/prefix, no empty name.
pub fn check_relative_path(rel: &str) -> Result<(), Problem> {
    if rel.trim().is_empty() {
        return Err(Problem::new("path_empty", "artifact path is empty"));
    }
    if rel.contains('\0') {
        return Err(Problem::new("path_bad", "artifact path has a NUL byte"));
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(Problem::new(
            "path_absolute",
            format!("artifact path is absolute: {}", rel),
        ));
    }
    for comp in p.components() {
        match comp {
            Component::ParentDir => {
                return Err(Problem::new(
                    "path_traversal",
                    format!("artifact path escapes root: {}", rel),
                ));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(Problem::new(
                    "path_absolute",
                    format!("artifact path is absolute: {}", rel),
                ));
            }
            _ => {}
        }
    }
    if rel.contains(':')
        || rel
            .split('/')
            .any(|part| part.is_empty() || part.ends_with(['.', ' ']))
    {
        return Err(Problem::new("path_bad", "ambiguous artifact path"));
    }
    if rel.contains('\\') {
        return Err(Problem::new(
            "path_separator",
            format!("use forward slashes only in artifact paths: {}", rel),
        ));
    }
    Ok(())
}

/// Build an artifact from bytes: validates the path, size and executable
/// content rule, and records the SHA-256 digest.
pub fn seal_artifact(
    id: &str,
    scenario_id: &str,
    side: Side,
    relative_path: &str,
    kind: ArtifactKind,
    bytes: &[u8],
    redacted: bool,
) -> Result<Artifact, Problem> {
    check_relative_path(relative_path)?;
    if is_executable_extension(relative_path) {
        return Err(Problem::new(
            "executable_content",
            format!("executable artifact type is refused: {}", relative_path),
        ));
    }
    if bytes.len() as u64 > MAX_ARTIFACT_BYTES {
        return Err(Problem::new(
            "oversized",
            format!(
                "artifact {} is {} bytes (max {})",
                relative_path,
                bytes.len(),
                MAX_ARTIFACT_BYTES
            ),
        ));
    }
    Ok(Artifact {
        id: id.to_string(),
        scenario_id: scenario_id.to_string(),
        side,
        relative_path: relative_path.to_string(),
        bytes: bytes.len() as u64,
        sha256: sha256_hex(bytes),
        kind,
        redacted,
    })
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Validate a manifest on its own (no file I/O). Every problem is reported.
pub fn validate_manifest(m: &Manifest) -> Vec<Problem> {
    let mut out = Vec::new();
    if m.manifest_version != MANIFEST_VERSION {
        out.push(Problem::new(
            "version",
            format!(
                "manifest version {} is not supported (expected {})",
                m.manifest_version, MANIFEST_VERSION
            ),
        ));
    }
    for (name, v) in [
        ("project_id", &m.project_id),
        ("ticket_id", &m.ticket_id),
        ("run_id", &m.run_id),
        ("attempt_id", &m.attempt_id),
        ("owner", &m.owner),
        ("candidate_revision", &m.candidate_revision),
    ] {
        if v.trim().is_empty() {
            out.push(Problem::new("field_empty", format!("{} is empty", name)));
        }
    }
    if m.source_revision.trim().is_empty() {
        out.push(Problem::new(
            "baseline_missing",
            "source revision is missing; a missing baseline stays missing and cannot be fabricated",
        ));
    }
    let mut seen_ids = std::collections::BTreeSet::new();
    let mut seen_paths = std::collections::BTreeSet::new();
    for a in &m.artifacts {
        if a.id.trim().is_empty() {
            out.push(Problem::new("artifact_id", "artifact id is empty"));
        } else if !seen_ids.insert(a.id.clone()) {
            out.push(Problem::new(
                "artifact_duplicate",
                format!("duplicate artifact id {}", a.id),
            ));
        }
        if let Err(p) = check_relative_path(&a.relative_path) {
            out.push(p);
        } else {
            if !seen_paths.insert(a.relative_path.clone()) {
                out.push(Problem::new(
                    "artifact_path_duplicate",
                    format!("two artifacts share path {}", a.relative_path),
                ));
            }
            if is_executable_extension(&a.relative_path) {
                out.push(Problem::new(
                    "executable_content",
                    format!("executable artifact type is refused: {}", a.relative_path),
                ));
            }
        }
        if a.bytes > MAX_ARTIFACT_BYTES {
            out.push(Problem::new(
                "oversized",
                format!("artifact {} is too large: {}", a.id, a.bytes),
            ));
        }
        if !hex64(&a.sha256) {
            out.push(Problem::new(
                "digest_bad",
                format!("artifact {} has no valid sha256 digest", a.id),
            ));
        }
    }
    if m.review_status == ReviewStatus::ReadyForReview {
        if m.artifacts.is_empty() {
            out.push(Problem::new(
                "no_artifacts",
                "ready for review needs at least one artifact",
            ));
        }
        if m.redaction_status == RedactionStatus::Redacted
            && m.artifacts.iter().any(|a| !a.redacted)
        {
            out.push(Problem::new(
                "redaction_mismatch",
                "unredacted item in a redacted manifest",
            ));
        }
        if m.redaction_status == RedactionStatus::Pending {
            out.push(Problem::new(
                "redaction_pending",
                "ready for review needs finished redaction",
            ));
        }
    }
    out
}

/// Scenario coverage against the contract: each required scenario needs its
/// declared proof pair. For image pairs that means a Before and an After.
pub fn missing_scenarios(contract: &CaptureContract, m: &Manifest) -> Vec<String> {
    let mut out = Vec::new();
    for sc in &contract.required_scenarios {
        let arts: Vec<&Artifact> = m
            .artifacts
            .iter()
            .filter(|a| &a.scenario_id == sc)
            .collect();
        let ok = match contract.proof_type {
            ProofType::ImagePair => {
                arts.iter()
                    .any(|a| a.side == Side::Before && a.kind == ArtifactKind::Image)
                    && arts
                        .iter()
                        .any(|a| a.side == Side::After && a.kind == ArtifactKind::Image)
            }
            ProofType::Mixed => !arts.is_empty(),
            _ => arts
                .iter()
                .any(|a| a.side == Side::After || a.side == Side::None),
        };
        if !ok {
            out.push(sc.clone());
        }
    }
    out
}

/// Verify artifacts on disk under `root`: regular file, inside root after
/// canonicalization (no symlink escape), exact size, exact SHA-256. The
/// manifest is not trusted: every field is checked against the bytes.
pub fn verify_artifacts(m: &Manifest, root: &Path) -> Vec<Problem> {
    let mut out = validate_manifest(m);
    let root_canon = match fs::canonicalize(root) {
        Ok(p) => p,
        Err(e) => {
            out.push(Problem::new(
                "root",
                format!("evidence root unreadable: {}", e),
            ));
            return out;
        }
    };
    for a in &m.artifacts {
        if check_relative_path(&a.relative_path).is_err() {
            continue;
        }
        let p = root.join(&a.relative_path);
        let canon = match fs::canonicalize(&p) {
            Ok(c) => c,
            Err(e) => {
                out.push(Problem::new(
                    "artifact_missing",
                    format!("{}: {}", a.relative_path, e),
                ));
                continue;
            }
        };
        if !canon.starts_with(&root_canon) {
            out.push(Problem::new(
                "link_escape",
                format!("{} resolves outside the evidence root", a.relative_path),
            ));
            continue;
        }
        let meta = match fs::metadata(&canon) {
            Ok(m) => m,
            Err(e) => {
                out.push(Problem::new(
                    "artifact_missing",
                    format!("{}: {}", a.relative_path, e),
                ));
                continue;
            }
        };
        if !meta.is_file() {
            out.push(Problem::new(
                "artifact_not_file",
                format!("{} is not a regular file", a.relative_path),
            ));
            continue;
        }
        if meta.len() != a.bytes {
            out.push(Problem::new(
                "size_mismatch",
                format!(
                    "{} is {} bytes, manifest says {}",
                    a.relative_path,
                    meta.len(),
                    a.bytes
                ),
            ));
        }
        if meta.len() > MAX_ARTIFACT_BYTES {
            out.push(Problem::new(
                "oversized",
                format!("{} exceeds artifact limit", a.relative_path),
            ));
            continue;
        }
        match fs::read(&canon) {
            Ok(bytes) => {
                let digest = sha256_hex(&bytes);
                if digest != a.sha256 {
                    out.push(Problem::new(
                        "digest_mismatch",
                        format!(
                            "{} digest {} does not match manifest {}",
                            a.relative_path, digest, a.sha256
                        ),
                    ));
                }
            }
            Err(e) => out.push(Problem::new(
                "artifact_unreadable",
                format!("{}: {}", a.relative_path, e),
            )),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Atomic manifest write and recovery
// ---------------------------------------------------------------------------

pub(super) fn safe_component(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Write the manifest into `<root>/manifests/<ticket>-<attempt>/manifest.json`
/// through a staging directory and rename, then write `.complete` as the last step.
/// Refuses to overwrite an attempt that is already complete (immutable).
pub fn write_manifest_atomic(root: &Path, m: &Manifest) -> Result<PathBuf, String> {
    if m.review_status == ReviewStatus::ReadyForReview
        && m.redaction_status == RedactionStatus::Pending
    {
        return Err("ready for review needs finished redaction".into());
    }
    let problems = verify_artifacts(m, root);
    if !problems.is_empty() {
        let list: Vec<String> = problems
            .iter()
            .map(|p| format!("{}: {}", p.code, p.detail))
            .collect();
        return Err(format!("manifest invalid: {}", list.join("; ")));
    }
    let dir = root.join("manifests").join(format!(
        "{}-{}",
        safe_component(&m.ticket_id),
        safe_component(&m.attempt_id)
    ));
    let parent = dir.parent().unwrap();
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    if !parent
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(root.canonicalize().map_err(|e| e.to_string())?)
    {
        return Err("manifest directory escapes evidence root".into());
    }
    if dir.try_exists().map_err(|e| e.to_string())? {
        return Err(format!(
            "attempt {} already complete or occupied",
            m.attempt_id
        ));
    }
    let staging = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec_pretty(m).map_err(|e| e.to_string())?;
    fs::write(staging.path().join("manifest.json"), json).map_err(|e| e.to_string())?;
    fs::write(staging.path().join(COMPLETE_MARKER), b"complete\n").map_err(|e| e.to_string())?;
    fs::rename(staging.path(), &dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Read published evidence locally. Never interpret an artifact as a command.
pub(super) fn load_attempt(root: &Path, attempt: &str) -> Result<Manifest, String> {
    if attempt.is_empty()
        || !attempt
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("expected a single attempt directory name".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let dir = root.join("manifests").join(attempt);
    if !attempt_is_complete(&dir) {
        return Err("missing or incomplete attempt".into());
    }
    let path = dir
        .join("manifest.json")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.starts_with(&root)
        || !path.is_file()
        || path.metadata().map_err(|e| e.to_string())?.len() > 4_194_304
    {
        return Err("invalid manifest location or size".into());
    }
    let m: Manifest = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if format!(
        "{}-{}",
        safe_component(&m.ticket_id),
        safe_component(&m.attempt_id)
    ) != attempt
    {
        return Err("manifest identity does not match this attempt".into());
    }
    Ok(m)
}

fn inspect_attempt(root: &Path, attempt: &str) -> Result<Vec<Problem>, String> {
    Ok(verify_artifacts(&load_attempt(root, attempt)?, root))
}

/// Explicit local import only. Never execute a manifest command, copy files
/// into another project, or import an approval from an untrusted bundle.
fn stage(root: &Path, source: &Path) -> Result<PathBuf, String> {
    if !source.is_file() || source.metadata().map_err(|e| e.to_string())?.len() > 4_194_304 {
        return Err("select a local manifest up to 4 MiB".into());
    }
    let m: Manifest = serde_json::from_slice(&fs::read(source).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if m.review_status != ReviewStatus::ReadyForReview {
        return Err("only ready-for-review evidence can be staged".into());
    }
    write_manifest_atomic(root, &m)
}

pub fn verify_cli(args: &[String]) -> i32 {
    let [op, root, attempt] = args else {
        eprintln!("usage: buffdeck-msg evidence verify ROOT ATTEMPT");
        return 2;
    };
    if op == "stage" {
        return match stage(Path::new(root), Path::new(attempt)) {
            Ok(path) => {
                println!("{}", path.display());
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    if op != "verify" {
        eprintln!("expected verify");
        return 2;
    }
    match inspect_attempt(Path::new(root), attempt) {
        Ok(problems) => {
            println!(
                "{}",
                serde_json::json!({"integrity_ok": problems.is_empty(), "problems": problems})
            );
            i32::from(!problems.is_empty())
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// True when a completed attempt has both manifest and marker.
pub fn attempt_is_complete(dir: &Path) -> bool {
    dir.join("manifest.json").is_file() && dir.join(COMPLETE_MARKER).is_file()
}

/// Mark a failed capture as an explicit incomplete state, never success.
pub fn mark_capture_failed(m: &Manifest, limitation: impl Into<String>) -> Manifest {
    let mut out = m.clone();
    out.review_status = ReviewStatus::CaptureFailed;
    out.limitations.push(limitation.into());
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryPlan {
    pub status: ReviewStatus,
    /// Scenarios whose artifacts are missing or corrupt and need a retry.
    pub retry_capture: Vec<String>,
    /// Artifacts that verified and can be kept as-is on resume.
    pub keep_artifacts: Vec<String>,
    /// True when the attempt can resume without recapturing valid items.
    pub resumable: bool,
}

/// Build a resume plan from a failed or interrupted capture. Valid artifacts
/// are kept; missing or corrupt ones are retried. No problem at all means the
/// attempt is ready, not failed.
pub fn recovery_plan(
    contract: &CaptureContract,
    m: &Manifest,
    problems: &[Problem],
) -> RecoveryPlan {
    let bad_paths: Vec<String> = problems
        .iter()
        .filter(|p| {
            matches!(
                p.code.as_str(),
                "artifact_missing"
                    | "digest_mismatch"
                    | "size_mismatch"
                    | "link_escape"
                    | "artifact_unreadable"
                    | "artifact_not_file"
            )
        })
        .map(|p| p.detail.clone())
        .collect();
    let mut retry: Vec<String> = Vec::new();
    let mut keep: Vec<String> = Vec::new();
    for a in &m.artifacts {
        let broken = bad_paths.iter().any(|d| d.contains(&a.relative_path));
        if broken {
            if !retry.contains(&a.scenario_id) {
                retry.push(a.scenario_id.clone());
            }
        } else {
            keep.push(a.id.clone());
        }
    }
    for sc in missing_scenarios(contract, m) {
        if !retry.contains(&sc) {
            retry.push(sc);
        }
    }
    let incomplete = m.review_status == ReviewStatus::CaptureFailed
        || problems.iter().any(|p| p.code != "redaction_pending");
    RecoveryPlan {
        status: if retry.is_empty()
            && !incomplete
            && m.review_status == ReviewStatus::ReadyForReview
        {
            ReviewStatus::ReadyForReview
        } else if retry.is_empty() && incomplete {
            ReviewStatus::Draft
        } else {
            ReviewStatus::CaptureFailed
        },
        resumable: !keep.is_empty() || !incomplete,
        retry_capture: retry,
        keep_artifacts: keep,
    }
}

// ---------------------------------------------------------------------------
// Fixture pairs (synthetic, no real screens, no secrets)
// ---------------------------------------------------------------------------

/// The seven scenarios from §7.2: empty, populated, long, offline, error,
/// keyboard focus and narrow.
pub const FIXTURE_SCENARIOS: [&str; 7] = [
    "empty",
    "populated",
    "long",
    "offline",
    "error",
    "keyboard_focus",
    "narrow",
];

pub fn fixture_contract(project: &str, ticket: &str) -> CaptureContract {
    CaptureContract {
        ticket_id: ticket.into(),
        goal: format!("Synthetic review pair for {} {}", project, ticket),
        exclusions: vec!["no real inboxes".into(), "no credentials".into()],
        acceptance_checklist: vec![
            "before and after at 1440x900".into(),
            "narrow 404x720 pair".into(),
            "offline and error states visible".into(),
        ],
        baseline_revision: Some("synthetic-base-0001".into()),
        required_scenarios: FIXTURE_SCENARIOS.iter().map(|s| s.to_string()).collect(),
        target_os: vec!["windows".into(), "linux".into()],
        viewports: vec![(1440, 900), (404, 720)],
        proof_type: ProofType::ImagePair,
        approver: "alex".into(),
        created_at_ms: 1_800_000_000_000,
    }
}

pub fn fixture_environment(viewport: (u32, u32)) -> Environment {
    Environment {
        os: "windows".into(),
        locale: "en-US".into(),
        timezone: "UTC".into(),
        font: "Segoe UI".into(),
        scale_pct: 100,
        viewport,
        scroll_anchor: "top".into(),
        theme: "midnight".into(),
        reduced_motion: false,
        sample_data_label: Some("synthetic sample data".into()),
    }
}

/// Build a complete synthetic image-pair manifest. Artifact bytes are small
/// deterministic text stand-ins, not PNGs, and are returned so the caller can
/// place them under its own temp root.
pub fn fixture_pair(ticket: &str) -> (Manifest, Vec<(String, Vec<u8>)>) {
    let mut m = Manifest {
        manifest_version: MANIFEST_VERSION,
        project_id: "synthetic-project".into(),
        ticket_id: ticket.into(),
        run_id: "run-synthetic-1".into(),
        attempt_id: "attempt-1".into(),
        owner: "buffdeck-fixture".into(),
        source_revision: "synthetic-base-0001".into(),
        candidate_revision: "synthetic-cand-0002".into(),
        environment: fixture_environment((1440, 900)),
        scenario_ids: FIXTURE_SCENARIOS.iter().map(|s| s.to_string()).collect(),
        captured_at_ms: 1_800_000_100_000,
        artifacts: Vec::new(),
        redaction_status: RedactionStatus::Redacted,
        commands: vec![CommandSummary {
            label: "test".into(),
            command: "cargo test --bin buffdeck finish::".into(),
            exit_status: Some(0),
        }],
        exit_status: Some(0),
        changed_files: vec!["src/views_one/mod.rs".into()],
        limitations: vec!["synthetic fixture: no real window capture".into()],
        rollback_ref: Some("revert synthetic-cand-0002".into()),
        review_status: ReviewStatus::ReadyForReview,
    };
    let mut files = Vec::new();
    for sc in FIXTURE_SCENARIOS {
        for (side, name) in [(Side::Before, "before"), (Side::After, "after")] {
            let rel = format!("{}/{}-{}.txt", ticket, name, sc);
            let bytes = format!("synthetic {} {} {} for {}", name, ticket, sc, sc).into_bytes();
            let a = seal_artifact(
                &format!("{}-{}-{}", ticket, name, sc),
                sc,
                side,
                &rel,
                ArtifactKind::Image,
                &bytes,
                true,
            )
            .expect("fixture artifact seals");
            m.artifacts.push(a);
            files.push((rel, bytes));
        }
    }
    (m, files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-evidence-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_files(root: &Path, files: &[(String, Vec<u8>)]) {
        for (rel, bytes) in files {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, bytes).unwrap();
        }
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn fixture_pair_validates_and_verifies_on_disk() {
        let (m, files) = fixture_pair("finish-e2");
        let problems = validate_manifest(&m);
        assert!(problems.is_empty(), "{:?}", problems);
        let contract = fixture_contract("synthetic-project", "finish-e2");
        assert!(missing_scenarios(&contract, &m).is_empty());
        let root = temp_root("fixture");
        write_files(&root, &files);
        let p = verify_artifacts(&m, &root);
        assert!(p.is_empty(), "{:?}", p);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn path_traversal_absolute_links_and_executables_are_refused() {
        assert_eq!(
            check_relative_path("../secret.png").unwrap_err().code,
            "path_traversal"
        );
        assert_eq!(
            check_relative_path("/etc/passwd").unwrap_err().code,
            "path_absolute"
        );
        assert_eq!(
            check_relative_path("a/../../b.png").unwrap_err().code,
            "path_traversal"
        );
        assert_eq!(
            check_relative_path("a\\b.png").unwrap_err().code,
            "path_separator"
        );
        let exe = seal_artifact(
            "a",
            "s",
            Side::After,
            "bin/tool.exe",
            ArtifactKind::Image,
            b"x",
            true,
        );
        assert_eq!(exe.unwrap_err().code, "executable_content");
        let big = vec![0u8; (MAX_ARTIFACT_BYTES as usize) + 1];
        let over = seal_artifact(
            "a",
            "s",
            Side::After,
            "big.png",
            ArtifactKind::Image,
            &big,
            true,
        );
        assert_eq!(over.unwrap_err().code, "oversized");
    }

    #[test]
    fn tampered_bytes_size_and_digest_are_caught() {
        let (m, files) = fixture_pair("finish-e2");
        let root = temp_root("tamper");
        write_files(&root, &files);
        let target = files[0].0.clone();
        fs::write(root.join(&target), b"changed after manifest").unwrap();
        let problems = verify_artifacts(&m, &root);
        let codes: Vec<&str> = problems.iter().map(|p| p.code.as_str()).collect();
        assert!(codes.contains(&"size_mismatch"), "{:?}", codes);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn symlink_escaping_root_is_refused() {
        let (mut m, files) = fixture_pair("finish-e2");
        let root = temp_root("link");
        write_files(&root, &files);
        let outside = temp_root("outside");
        let outside_file = outside.join("secret.txt");
        fs::write(&outside_file, b"outside").unwrap();
        let rel = "finish-e2/escape.txt";
        let leak = seal_artifact(
            "leak",
            "empty",
            Side::After,
            rel,
            ArtifactKind::Text,
            b"outside",
            true,
        )
        .unwrap();
        m.artifacts.push(leak);
        // Symlink (or junction-like copy fallback): on Windows without privilege
        // the link fails, so the test only asserts when the link exists.
        let link = root.join(rel);
        let made = {
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&outside_file, &link).is_ok()
            }
            #[cfg(windows)]
            {
                std::os::windows::fs::symlink_file(&outside_file, &link).is_ok()
            }
        };
        if made {
            let problems = verify_artifacts(&m, &root);
            assert!(
                problems.iter().any(|p| p.code == "link_escape"),
                "{:?}",
                problems
            );
        }
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn ready_for_review_needs_artifacts_and_finished_redaction() {
        let (mut m, _) = fixture_pair("finish-e2");
        m.artifacts.clear();
        let codes: Vec<String> = validate_manifest(&m).into_iter().map(|p| p.code).collect();
        assert!(codes.contains(&"no_artifacts".into()));
        let (mut m2, _) = fixture_pair("finish-e2");
        m2.artifacts[0].redacted = false;
        assert!(
            validate_manifest(&m2)
                .iter()
                .any(|p| p.code == "redaction_mismatch")
        );
        m2.redaction_status = RedactionStatus::Pending;
        let codes: Vec<String> = validate_manifest(&m2).into_iter().map(|p| p.code).collect();
        assert!(codes.contains(&"redaction_pending".into()));
    }

    #[test]
    fn missing_baseline_stays_missing_not_invented() {
        let (mut m, _) = fixture_pair("finish-e2");
        m.source_revision = String::new();
        let codes: Vec<String> = validate_manifest(&m).into_iter().map(|p| p.code).collect();
        assert!(codes.contains(&"baseline_missing".into()));
    }

    #[test]
    fn contract_reports_missing_scenario_pairs() {
        let contract = fixture_contract("synthetic-project", "finish-e2");
        let (mut m, _) = fixture_pair("finish-e2");
        // Drop the narrow After artifact: the narrow pair is incomplete.
        m.artifacts
            .retain(|a| !(a.scenario_id == "narrow" && a.side == Side::After));
        assert_eq!(missing_scenarios(&contract, &m), vec!["narrow".to_string()]);
        let (mut m2, _) = fixture_pair("finish-e2");
        m2.artifacts.retain(|a| a.scenario_id != "offline");
        assert_eq!(
            missing_scenarios(&contract, &m2),
            vec!["offline".to_string()]
        );
    }

    #[test]
    fn stage_does_not_import_approvals_or_execute_commands() {
        let temp = tempfile::tempdir().unwrap();
        let (mut m, files) = fixture_pair("import");
        write_files(temp.path(), &files);
        let source = temp.path().join("input.json");
        m.review_status = ReviewStatus::Accepted;
        fs::write(&source, serde_json::to_vec(&m).unwrap()).unwrap();
        assert!(stage(temp.path(), &source).is_err());
        m.review_status = ReviewStatus::ReadyForReview;
        m.commands[0].command = "this is data only".into();
        fs::write(&source, serde_json::to_vec(&m).unwrap()).unwrap();
        assert!(attempt_is_complete(&stage(temp.path(), &source).unwrap()));
        assert!(stage(temp.path(), &source).is_err());
    }

    #[test]
    fn publication_requires_actual_artifacts() {
        let root = tempfile::tempdir().unwrap();
        let (m, files) = fixture_pair("missing");
        assert!(write_manifest_atomic(root.path(), &m).is_err());
        write_files(root.path(), &files);
        fs::write(root.path().join(&files[0].0), b"changed").unwrap();
        assert!(write_manifest_atomic(root.path(), &m).is_err());
        assert!(!root.path().join("manifests").exists());
    }

    #[test]
    fn atomic_write_sets_marker_and_refuses_second_write() {
        let root = temp_root("atomic");
        let (m, files) = fixture_pair("finish-e2");
        write_files(&root, &files);
        let dir = write_manifest_atomic(&root, &m).unwrap();
        assert!(attempt_is_complete(&dir));
        let name = dir.file_name().unwrap().to_str().unwrap();
        assert!(inspect_attempt(&root, name).unwrap().is_empty());
        assert!(inspect_attempt(&root, "../outside").is_err());
        assert!(
            !dir.join("manifest.json.tmp").exists(),
            "no temp file left behind"
        );
        let again = write_manifest_atomic(&root, &m).unwrap_err();
        assert!(again.contains("already complete"), "{}", again);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn invalid_manifest_is_not_written_and_leaves_no_marker() {
        let root = temp_root("invalid");
        let (mut m, _) = fixture_pair("finish-e2");
        m.artifacts[0].relative_path = "../escape.txt".into();
        let err = write_manifest_atomic(&root, &m).unwrap_err();
        assert!(err.contains("path_traversal"), "{}", err);
        assert!(
            !root
                .join("manifests")
                .join("finish-e2-attempt-1")
                .join(COMPLETE_MARKER)
                .exists()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_capture_is_explicit_and_resume_keeps_valid_items() {
        let contract = fixture_contract("synthetic-project", "finish-e2");
        let (m, files) = fixture_pair("finish-e2");
        let failed = mark_capture_failed(&m, "screen capture failed for offline and error");
        assert_eq!(failed.review_status, ReviewStatus::CaptureFailed);
        assert!(failed.limitations.iter().any(|l| l.contains("offline")));
        // One artifact corrupt on disk, the rest valid.
        let root = temp_root("resume");
        write_files(&root, &files);
        let target = files
            .iter()
            .find(|(r, _)| r.ends_with("after-offline.txt"))
            .unwrap()
            .0
            .clone();
        fs::write(root.join(&target), b"corrupt").unwrap();
        let mut failed = failed;
        // Resume uses the manifest as captured; mark it Capturing with one corrupt file.
        failed.review_status = ReviewStatus::Capturing;
        let problems = verify_artifacts(&failed, &root);
        assert!(problems.iter().all(|p| p.code != "redaction_pending"));
        let plan = recovery_plan(&contract, &failed, &problems);
        assert!(
            plan.retry_capture.contains(&"offline".to_string()),
            "{:?}",
            plan
        );
        assert_eq!(plan.keep_artifacts.len(), 13);
        assert!(plan.resumable);
        // Missing artifact (file deleted) also goes to retry.
        fs::remove_file(root.join(files[0].0.clone())).unwrap();
        let problems = verify_artifacts(&failed, &root);
        let plan = recovery_plan(&contract, &failed, &problems);
        assert!(plan.retry_capture.contains(&"empty".to_string()));
        assert!(!plan.keep_artifacts.contains(&failed.artifacts[0].id));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn recovery_with_all_valid_and_ready_is_ready_and_keeps_everything() {
        let contract = fixture_contract("synthetic-project", "finish-e2");
        let (m, files) = fixture_pair("finish-e2");
        let root = temp_root("ready");
        write_files(&root, &files);
        let problems = verify_artifacts(&m, &root);
        let plan = recovery_plan(&contract, &m, &problems);
        assert!(plan.retry_capture.is_empty(), "{:?}", plan);
        assert_eq!(plan.keep_artifacts.len(), 14);
        assert_eq!(plan.status, ReviewStatus::ReadyForReview);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unsupported_schema_version_stays_read_only_and_explained() {
        let (mut m, _) = fixture_pair("finish-e2");
        m.manifest_version = 99;
        let problems = validate_manifest(&m);
        assert!(problems.iter().any(|p| p.code == "version"));
        let root = temp_root("version");
        assert!(write_manifest_atomic(&root, &m).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
