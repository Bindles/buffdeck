//! Setup command handlers (`open-folder`, `new-project`, `projmap`, `send-to-pc`) for the `buffdeck-msg` CLI.

use super::super::common::{CtlEnv, ctl_request, print_preflight};
use serde_json::{Value, json};

pub(super) fn open_folder_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let folder = rest.join(" ");
    let folder = folder.trim();
    if folder.is_empty() {
        eprintln!("buffdeck-msg: missing folder. Try: buffdeck-msg open-folder <folder>");
        return 1;
    }
    let body = json!({"folder": folder}).to_string();
    match ctl_request(env, "POST", "/ctl/open-folder", Some(&body), 4000) {
        Ok(resp) => {
            let v = serde_json::from_str::<Value>(&resp).unwrap_or(Value::Null);
            let path = v.get("folder").and_then(|x| x.as_str()).unwrap_or(folder);
            println!("Asked BuffDeck to open {}", path);
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

pub(super) fn new_project_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let mut name_parts: Vec<String> = Vec::new();
    let mut idea = String::new();
    let mut full = false;
    let mut check_only = false;
    let mut i = 0;
    while i < rest.len() {
        let w = rest[i].as_str();
        match w {
            "--idea" => {
                let Some(v) = rest.get(i + 1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                    eprintln!("buffdeck-msg: --idea needs some text");
                    return 1;
                };
                idea = v.to_string();
                i += 2;
                continue;
            }
            "--full" | "--projmap" => full = true,
            "--simple" => full = false,
            "--check" | "--check-only" => check_only = true,
            other if other.starts_with("--idea=") => {
                let v = other[7..].trim();
                if v.is_empty() {
                    eprintln!("buffdeck-msg: --idea needs some text");
                    return 1;
                }
                idea = v.to_string();
            }
            other => name_parts.push(other.to_string()),
        }
        i += 1;
    }
    let name = name_parts.join(" ");
    let name = name.trim();
    if name.is_empty() {
        eprintln!(
            "buffdeck-msg: missing project name. Try: buffdeck-msg new-project <name> [--idea <text>] [--full] [--check]"
        );
        return 1;
    }
    if check_only {
        let body = json!({"name": name, "idea": idea}).to_string();
        return match ctl_request(env, "POST", "/ctl/project-check", Some(&body), 6000) {
            Ok(resp) => {
                let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
                let valid = v.get("valid").and_then(|b| b.as_bool()).unwrap_or(false);
                print_preflight(&v);
                if valid { 0 } else { 1 }
            }
            Err(e) => {
                eprintln!("buffdeck-msg: {}", e);
                1
            }
        };
    }
    let body = json!({"name": name, "idea": idea, "full": full}).to_string();
    match ctl_request(env, "POST", "/ctl/new-project", Some(&body), 10_000) {
        Ok(resp) => {
            let v = serde_json::from_str::<Value>(&resp).unwrap_or(Value::Null);
            if let Some(checks) = v.get("checks") {
                print_preflight(checks);
            }
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
            println!(
                "Created {} and asked BuffDeck to open it in the next free account tab",
                path
            );
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

pub(super) fn projmap_cli(env: &CtlEnv) -> i32 {
    match ctl_request(env, "POST", "/ctl/open-projmap", Some("{}"), 8000) {
        Ok(resp) => {
            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            let msg = v
                .get("message")
                .and_then(|x| x.as_str())
                .unwrap_or("Opened ProjMap.");
            println!("{}", msg);
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}

pub(super) fn send_to_pc_cli(env: &CtlEnv, rest: &[String]) -> i32 {
    let path = rest.join(" ");
    let path = path.trim();
    if path.is_empty() {
        eprintln!("buffdeck-msg: missing path. Try: buffdeck-msg send-to-pc <path>");
        return 1;
    }
    let body = json!({"path": path}).to_string();
    match ctl_request(env, "POST", "/ctl/send-to-pc", Some(&body), 15_000) {
        Ok(resp) => {
            let v: Value = serde_json::from_str(&resp).unwrap_or(Value::Null);
            let msg = v
                .get("message")
                .and_then(|x| x.as_str())
                .unwrap_or("Put on the shared clipboard.");
            println!("{}", msg);
            0
        }
        Err(e) => {
            eprintln!("buffdeck-msg: {}", e);
            1
        }
    }
}
