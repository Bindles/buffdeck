//! Project-local HTML/text file reads for the readable preview.

use super::*;

pub(super) fn validate_rel_path(rel: &str) -> Result<String, String> {
    let rel = rel.trim();
    if rel.is_empty() {
        return Err("Enter a local HTML file path such as index.html.".into());
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err("Local preview paths must be relative to the project folder.".into());
    }
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return Err("Preview path must stay inside the project folder.".into()),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Enter a local HTML file path such as index.html.".into());
    }
    let clean = clean.to_string_lossy().replace('\\', "/");
    for part in clean.split('/') {
        let norm = part.trim_end_matches(['.', ' ']).to_ascii_lowercase();
        if norm == ".git"
            || crate::code::CODE_SKIP_DIRS
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&norm))
        {
            return Err(format!(
                "{} is a hidden or build folder and is not previewed here",
                part
            ));
        }
    }
    Ok(clean)
}

pub(super) fn read_local_file(
    root: &Path,
    rel: &str,
    max_bytes: usize,
) -> Result<(Vec<u8>, bool), String> {
    let clean = validate_rel_path(rel)?;
    let root_canon = fs::canonicalize(root).map_err(|e| format!("cannot open folder: {}", e))?;
    if !root_canon.is_dir() {
        return Err("not a folder".into());
    }
    let mut target = root_canon.clone();
    for part in clean.split('/') {
        target.push(part);
        match fs::symlink_metadata(&target) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err("preview path uses a symbolic link, so it is refused".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(format!("file not found: {}", clean));
            }
            Err(e) => return Err(format!("cannot read {}: {}", clean, e)),
        }
    }
    let meta = fs::metadata(&target).map_err(|e| format!("cannot read {}: {}", clean, e))?;
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    let mut f = fs::File::open(&target).map_err(|e| format!("cannot read {}: {}", clean, e))?;
    let mut bytes = Vec::new();
    let mut take = Read::by_ref(&mut f).take((max_bytes as u64) + 1);
    take.read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read {}: {}", clean, e))?;
    let truncated = bytes.len() > max_bytes;
    if truncated {
        bytes.truncate(max_bytes);
    }
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Err("binary file; the preview shows text and HTML only".into());
    }
    Ok((bytes, truncated))
}
