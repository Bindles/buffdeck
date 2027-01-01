//! Read-only, ticket-scoped proof. A successful check grants no authority to accept.
use super::evidence::*;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub struct Review {
    pub manifest: Manifest,
    pub issues: Vec<String>,
    pub scenarios: Vec<String>,
    pub root: PathBuf,
}

pub fn check_revision(m: &Manifest, head: Option<&str>) -> Result<(), String> {
    match head {
        None | Some("") => Err("Cannot verify the current Git revision.".into()),
        Some(revision) if revision != m.candidate_revision => {
            Err("Stale evidence. HEAD has changed. Capture the current revision again.".into())
        }
        _ => Ok(()),
    }
}

fn local_child(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let path = path
        .canonicalize()
        .map_err(|_| "Evidence path unavailable.")?;
    if !path.starts_with(root) {
        return Err("Evidence outside this project was refused.".into());
    }
    Ok(path)
}

/// Read only completed attempts inside the selected project. Do not silently
/// fall back to an older attempt if the newest one cannot be inspected.
pub fn inspect(project: &Path, ticket: &str) -> Result<Review, String> {
    let project = project
        .canonicalize()
        .map_err(|_| "Project folder unavailable.")?;
    let folder = project.join(".buffdeck/evidence");
    if !folder.is_dir() {
        return Err("No local evidence yet. Capture proof for this ticket before review.".into());
    }
    let root = local_child(&project, &folder)?;
    let dir = local_child(&root, &root.join("manifests"))?;
    let prefix = format!("{}-", safe_component(ticket));
    let mut attempts = Vec::new();
    for entry in fs::read_dir(dir).map_err(|_| "Cannot read evidence folder.")? {
        let entry = entry.map_err(|_| "Cannot inspect an evidence entry.")?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(&prefix) {
            continue;
        }
        let path = local_child(&root, &entry.path())?;
        if path != entry.path() || !path.is_dir() {
            return Err("Unexpected attempt directory.".into());
        }
        let m = load_attempt(&root, &name)?;
        if m.ticket_id == ticket {
            attempts.push(m);
        }
    }
    let manifest = attempts
        .into_iter()
        .max_by_key(|m| (m.captured_at_ms, m.attempt_id.clone()))
        .ok_or("No completed attempts for this ticket.")?;
    let mut issues: Vec<_> = verify_artifacts(&manifest, &root)
        .into_iter()
        .map(|p| p.code)
        .collect();
    if let Err(reason) =
        check_revision(&manifest, crate::code::review_revision(&project).as_deref())
    {
        issues.push(reason);
    }
    if manifest.exit_status != Some(0) || manifest.commands.iter().any(|c| c.exit_status != Some(0))
    {
        issues.push("One or more checks failed or have no result.".into());
    }
    if manifest.review_status != ReviewStatus::ReadyForReview {
        issues.push("This attempt is not ready for review.".into());
    }
    let mut scenarios = manifest.scenario_ids.clone();
    for a in &manifest.artifacts {
        if !scenarios.contains(&a.scenario_id) {
            scenarios.push(a.scenario_id.clone());
        }
    }
    let contract = root
        .join("contracts")
        .join(format!("{}.json", safe_component(ticket)));
    let contract = local_child(&root, &contract)
        .ok()
        .filter(|p| p.is_file() && p.metadata().is_ok_and(|m| m.len() <= 262144))
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<CaptureContract>(&b).ok());
    match contract {
        Some(c) if c.ticket_id == ticket => {
            if c.baseline_revision.as_deref() != Some(manifest.source_revision.as_str()) {
                issues.push("Missing or mismatched baseline.".into());
            }
            for missing in missing_scenarios(&c, &manifest) {
                issues.push(format!(
                    "Missing evidence for {}",
                    super::events::redact_summary(&missing)
                ));
            }
        }
        _ => issues.push("Capture contract missing or unreadable.".into()),
    }
    Ok(Review {
        manifest,
        issues,
        scenarios,
        root,
    })
}

impl Review {
    /// Re-read the exact bytes displayed. Never pass a project path to the image loader.
    pub fn png(&self, scenario: &str, side: Side) -> Option<(Vec<u8>, u32, u32)> {
        let a = self.manifest.artifacts.iter().find(|a| {
            a.scenario_id == scenario && a.kind == ArtifactKind::Image && a.side == side
        })?;
        if self.manifest.redaction_status == RedactionStatus::Pending
            || (!a.redacted && self.manifest.redaction_status != RedactionStatus::NoSecrets)
            || a.bytes > MAX_ARTIFACT_BYTES
        {
            return None;
        }
        check_relative_path(&a.relative_path).ok()?;
        let path = local_child(&self.root, &self.root.join(&a.relative_path)).ok()?;
        if !path.is_file() {
            return None;
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(MAX_ARTIFACT_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 != a.bytes
            || sha256_hex(&bytes) != a.sha256
            || bytes.get(..16)? != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"
        {
            return None;
        }
        let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
        let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
        if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > 16_777_216 {
            return None;
        }
        let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
        if (decoded.width(), decoded.height()) != (w, h) {
            return None;
        }
        Some((bytes, w, h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_and_missing_revisions_cannot_pass() {
        let (m, _) = fixture_pair("A");
        assert!(check_revision(&m, Some(&m.candidate_revision)).is_ok());
        assert!(check_revision(&m, Some("different")).is_err());
        assert!(check_revision(&m, None).is_err());
    }

    #[test]
    fn preview_requires_real_verified_redacted_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let (mut m, _) = fixture_pair("A");
        let bytes = include_bytes!("../../docs/screens/finish-home/home-404x720.png");
        fs::write(dir.path().join("shot.png"), bytes).unwrap();
        m.artifacts = vec![
            seal_artifact(
                "test",
                "narrow",
                Side::After,
                "shot.png",
                ArtifactKind::Image,
                bytes,
                true,
            )
            .unwrap(),
        ];
        let mut r = Review {
            manifest: m,
            issues: vec![],
            scenarios: vec!["narrow".into()],
            root: dir.path().canonicalize().unwrap(),
        };
        let (_, w, h) = r.png("narrow", Side::After).unwrap();
        assert_eq!((w, h), (404, 720));
        r.manifest.artifacts[0].redacted = false;
        assert!(r.png("narrow", Side::After).is_none());
        r.manifest.artifacts[0].redacted = true;
        fs::write(dir.path().join("shot.png"), &bytes[..30]).unwrap();
        assert!(r.png("narrow", Side::After).is_none());
    }

    #[test]
    fn reads_only_selected_ticket_and_detects_corruption() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join(".buffdeck/evidence");
        let (m, files) = fixture_pair("A");
        for (name, data) in &files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        write_manifest_atomic(&root, &m).unwrap();
        assert!(inspect(temp.path(), "B").is_err());
        let r = inspect(temp.path(), "A").unwrap();
        assert!(r.issues.iter().any(|s| s.contains("contract")));
        assert!(r.png("empty", Side::Before).is_none());
        fs::write(root.join(&files[0].0), b"modified").unwrap();
        assert!(
            inspect(temp.path(), "A")
                .unwrap()
                .issues
                .iter()
                .any(|s| s == "digest_mismatch")
        );
    }
}
