//! Atomic per-file restore write used by UNDO TURN: temp file in the target
//! folder, fsync, optional permissions, then rename over the target.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

pub(super) fn atomic_restore_write(
    target: &Path,
    bytes: &[u8],
    perms: Option<fs::Permissions>,
) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "file has no parent folder".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("cannot create folder: {}", e))?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(
        ".{}.bd-snapshot-{}-{}.tmp",
        name,
        std::process::id(),
        stamp
    ));
    let res = (|| -> io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Some(p) = perms {
            fs::set_permissions(&tmp, p)?;
        }
        fs::rename(&tmp, target)?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot restore {}: {}", name, e));
    }
    Ok(())
}
