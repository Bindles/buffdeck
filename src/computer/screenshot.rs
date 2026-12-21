use super::encoding::{env_nonempty, png_dimensions};
use super::types::Screenshot;
use std::io::Read;
use std::path::Path;
use std::process::Command;

fn png_screenshot(path: &Path) -> Result<Screenshot, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("no screenshot file: {e}"))?;
    if meta.len() < 24 {
        return Err("screenshot command did not write a PNG file".into());
    }
    let mut head = [0u8; 24];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|e| format!("cannot read screenshot: {e}"))?;
    let (width, height) =
        png_dimensions(&head).ok_or("screenshot file is not a valid PNG (bad header)")?;
    Ok(Screenshot {
        path: path.to_path_buf(),
        width,
        height,
        bytes: meta.len(),
    })
}

#[cfg(target_os = "linux")]
fn linux_screenshot_plan(tool: &str, out: &Path) -> Vec<String> {
    match tool {
        "gnome-screenshot" => vec!["-f".into(), out.to_string_lossy().into_owned()],
        _ => vec![out.to_string_lossy().into_owned()],
    }
}

/// Capture the primary screen into `out_dir/shot-<ms>.png`.
pub fn screenshot(out_dir: &Path) -> Result<Screenshot, String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("cannot create screenshot folder: {e}"))?;
    let out = out_dir.join(format!("shot-{}.png", crate::util::now_ms()));
    if let Some(cmd) = env_nonempty("BUFFDECK_SCREENSHOT_CMD") {
        let status = Command::new(&cmd)
            .arg(&out)
            .status()
            .map_err(|e| format!("BUFFDECK_SCREENSHOT_CMD '{cmd}' failed to start: {e}"))?;
        if !status.success() {
            return Err(format!("screenshot command '{cmd}' exited with {status}"));
        }
        return png_screenshot(&out);
    }
    #[cfg(windows)]
    {
        let ps = super::windows::run_hidden_ps(
            super::windows::WINDOWS_SCREENSHOT_SCRIPT,
            &[("BD_SHOT_PATH", out.to_string_lossy().into_owned())],
        )?;
        if !ps.status.success() {
            let err = String::from_utf8_lossy(&ps.stderr);
            return Err(format!(
                "PowerShell screenshot failed: {}",
                crate::util::one_line(err.trim(), 200)
            ));
        }
        png_screenshot(&out)
    }
    #[cfg(target_os = "linux")]
    {
        use super::encoding::on_path;
        let mut errors: Vec<String> = Vec::new();
        for tool in ["grim", "scrot", "gnome-screenshot"] {
            if !on_path(tool) {
                continue;
            }
            let args = linux_screenshot_plan(tool, &out);
            let status = Command::new(tool).args(&args).status();
            match status {
                Ok(st) if st.success() => return png_screenshot(&out),
                Ok(st) => errors.push(format!("{tool} exited with {st}")),
                Err(e) => errors.push(format!("{tool} failed to start: {e}")),
            }
        }
        if errors.is_empty() {
            Err("no screenshot tool found: install grim (Omarchy/Hyprland), scrot, or gnome-screenshot".into())
        } else {
            Err(errors.join("; "))
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err("screenshots are supported on Windows and Linux only".into())
    }
}
