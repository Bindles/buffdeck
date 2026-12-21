use super::encoding::env_nonempty;
use super::types::Caps;
use std::path::PathBuf;

#[cfg(windows)]
pub(super) fn powershell_exe() -> Option<PathBuf> {
    crate::platform::powershell_program()
}

#[cfg_attr(not(windows), allow(dead_code))]
#[cfg(not(windows))]
pub(super) fn powershell_exe() -> Option<PathBuf> {
    None
}

#[cfg(target_os = "linux")]
fn platform_caps() -> (bool, bool, String) {
    use super::encoding::on_path;
    let shot_tool = ["grim", "scrot", "gnome-screenshot"]
        .into_iter()
        .find(|t| on_path(t));
    let mouse = on_path("ydotool");
    let typing = on_path("wtype") || mouse;
    let mut parts: Vec<&str> = Vec::new();
    if let Some(t) = shot_tool {
        parts.push(t);
    }
    if mouse {
        parts.push("ydotool");
    }
    if on_path("wtype") {
        parts.push("wtype");
    }
    let backend = if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join("+")
    };
    (shot_tool.is_some(), mouse || typing, backend)
}

#[cfg(windows)]
fn platform_caps() -> (bool, bool, String) {
    if powershell_exe().is_some() {
        (true, true, "powershell".to_string())
    } else {
        (false, false, "none".to_string())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn platform_caps() -> (bool, bool, String) {
    (false, false, "none".to_string())
}

/// What this computer can do right now, including env overrides.
pub fn caps() -> Caps {
    let shot_override = env_nonempty("BUFFDECK_SCREENSHOT_CMD").is_some();
    let input_override = env_nonempty("BUFFDECK_INPUT_CMD").is_some();
    let (base_shot, base_input, mut backend) = platform_caps();
    let screenshot = base_shot || shot_override;
    let input = base_input || input_override;
    if shot_override || input_override {
        if backend == "none" {
            backend = "custom command".into();
        } else {
            backend = format!("{backend}+custom command");
        }
    }
    Caps {
        os: format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH),
        screenshot,
        input,
        backend,
    }
}
