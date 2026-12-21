use super::encoding::env_nonempty;
use super::types::Action;
use std::process::Command;

/// Command plan for Linux input (`ydotool` mouse, `wtype` typing/keys).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn linux_input_plan(
    action: &Action,
    has_ydotool: bool,
    has_wtype: bool,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let s = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let need_ydotool = || {
        "mouse control on Linux needs ydotool (install ydotool and make sure its daemon runs)"
            .to_string()
    };
    let need_wtype = || {
        "key combos on Linux need wtype (install wtype); typing needs wtype or ydotool".to_string()
    };
    match action {
        Action::Move { x, y } => {
            if !has_ydotool {
                return Err(need_ydotool());
            }
            Ok(vec![(
                "ydotool".into(),
                s(&["mousemove", "-a", &x.to_string(), &y.to_string()]),
            )])
        }
        Action::Click { x, y } => {
            if !has_ydotool {
                return Err(need_ydotool());
            }
            Ok(vec![
                (
                    "ydotool".into(),
                    s(&["mousemove", "-a", &x.to_string(), &y.to_string()]),
                ),
                ("ydotool".into(), s(&["click", "0xC0"])),
            ])
        }
        Action::DoubleClick { x, y } => {
            if !has_ydotool {
                return Err(need_ydotool());
            }
            Ok(vec![
                (
                    "ydotool".into(),
                    s(&["mousemove", "-a", &x.to_string(), &y.to_string()]),
                ),
                ("ydotool".into(), s(&["click", "0xC0"])),
                ("ydotool".into(), s(&["click", "0xC0"])),
            ])
        }
        Action::Scroll { .. } => Err(
            "scroll on Linux is not supported by the ydotool bridge yet; use click/move or a desktop tool"
                .into(),
        ),
        Action::Type { text } => {
            if has_wtype {
                Ok(vec![("wtype".into(), vec![text.clone()])])
            } else if has_ydotool {
                Ok(vec![("ydotool".into(), vec!["type".into(), "--".into(), text.clone()])])
            } else {
                Err(need_wtype())
            }
        }
        Action::Key { combo } => {
            if !has_wtype {
                return Err(need_wtype());
            }
            let parts: Vec<String> = combo
                .split('+')
                .map(|p| p.trim().to_lowercase())
                .filter(|p| !p.is_empty())
                .collect();
            if parts.is_empty() {
                return Err(format!("empty key combo '{combo}'"));
            }
            let known = [
                "ctrl", "control", "shift", "alt", "super", "meta", "win",
            ];
            let mut args: Vec<String> = Vec::new();
            let mut mods: Vec<String> = Vec::new();
            let mut keys: Vec<String> = Vec::new();
            for (i, p) in parts.iter().enumerate() {
                let norm = match p.as_str() {
                    "control" | "ctrl" => "ctrl",
                    "meta" | "win" | "super" => "logo",
                    other if known.contains(&other) => other,
                    other => {
                        // A single non-modifier key is the key; anything else
                        // must be the last token.
                        if i + 1 == parts.len() {
                            keys.push(other.to_string());
                            continue;
                        }
                        return Err(format!("unknown modifier '{p}' in combo '{combo}'"));
                    }
                };
                mods.push(norm.to_string());
            }
            if keys.is_empty() {
                keys.push(mods.pop().unwrap_or_default());
            }
            for m in &mods {
                args.push("-M".into());
                args.push(m.clone());
            }
            for k in &keys {
                args.push("-k".into());
                args.push(k.clone());
            }
            for m in mods.iter().rev() {
                args.push("-m".into());
                args.push(m.clone());
            }
            Ok(vec![("wtype".into(), args)])
        }
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn run_plan(plan: &[(String, Vec<String>)]) -> Result<(), String> {
    for (program, args) in plan {
        let status = Command::new(program)
            .args(args)
            .status()
            .map_err(|e| format!("{program} failed to start: {e}"))?;
        if !status.success() {
            return Err(format!("{program} exited with {status}"));
        }
    }
    Ok(())
}

/// Run one input action on this computer. Opt-in only.
pub fn perform(action: &Action) -> Result<String, String> {
    if let Some(cmd) = env_nonempty("BUFFDECK_INPUT_CMD") {
        let mut c = Command::new(&cmd);
        c.arg(action.name());
        c.args(action.cli_args());
        let out = c
            .output()
            .map_err(|e| format!("BUFFDECK_INPUT_CMD '{cmd}' failed to start: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "input command '{cmd}' exited with {}: {}",
                out.status,
                crate::util::one_line(err.trim(), 160)
            ));
        }
        return Ok(format!("{} ok (custom command)", action.describe()));
    }
    #[cfg(windows)]
    {
        use super::encoding::hex_encode;
        use super::windows::{run_hidden_ps, sendkeys_escape, windows_input_script};
        let mut extra: Vec<(&str, String)> = Vec::new();
        if let Action::Type { text } = action {
            extra.push(("BD_TEXT_HEX", hex_encode(&sendkeys_escape(text))));
        }
        let script = windows_input_script(action)?;
        let out = run_hidden_ps(&script, &extra)?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "PowerShell input failed: {}",
                crate::util::one_line(err.trim(), 200)
            ));
        }
        Ok(format!("{} ok", action.describe()))
    }
    #[cfg(target_os = "linux")]
    {
        use super::encoding::on_path;
        let plan = linux_input_plan(action, on_path("ydotool"), on_path("wtype"))?;
        run_plan(&plan)?;
        Ok(format!("{} ok", action.describe()))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = action;
        Err("computer input is supported on Windows and Linux only".into())
    }
}
