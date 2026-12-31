use super::super::*;
use super::{HttpRequest, write_http};
use std::net::TcpStream;
use std::sync::Arc;

/// One value from a raw query string (`section=gate`), percent-decoded.
fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k != name {
            continue;
        }
        let v = v.replace('+', " ");
        let bytes = v.as_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                if let Some(b) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        return Some(String::from_utf8_lossy(&out).to_string());
    }
    None
}

pub(super) fn handle(ctl: &Arc<Control>, stream: &mut TcpStream, req: &HttpRequest) -> bool {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/ctl/targets") => {
            let text = ctl.targets_with_messages();
            write_http(stream, 200, "text/plain; charset=utf-8", &text);
        }
        ("POST", "/ctl/open-folder") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let folder = v
                .get("folder")
                .or_else(|| v.get("path"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let out = ctl.request_open_folder(folder);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/new-project") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let idea = v.get("idea").and_then(|x| x.as_str()).unwrap_or("");
            let full = v.get("full").and_then(|x| x.as_bool()).unwrap_or(false);
            let root = crate::project::projects_root();
            let out = new_project_response(ctl, &root, name, idea, full);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/project-check") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let idea = v.get("idea").and_then(|x| x.as_str()).unwrap_or("");
            let root = crate::project::projects_root();
            let (status, out) = project_check_response(&root, name, idea);
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/open-projmap") => {
            let (status, out) = open_projmap_response();
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/send-to-pc") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let path = v
                .get("path")
                .or_else(|| v.get("folder"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let (status, out) = send_to_pc_response(path);
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/pair-show") => {
            if !human_request(&req.body) {
                write_http(
                    stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return true;
            }
            let out = ctl.handle_pair_show();
            write_http(stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/pair-cancel") => {
            if !human_request(&req.body) {
                write_http(
                    stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return true;
            }
            ctl.cancel_pairing();
            write_http(
                stream,
                200,
                "application/json",
                &json!({"ok": true}).to_string(),
            );
        }
        ("POST", "/ctl/pair") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            if v.get("human").and_then(|x| x.as_bool()) != Some(true) {
                write_http(
                    stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return true;
            }
            let pc = v.get("pc").and_then(|x| x.as_str()).unwrap_or("");
            let code = v.get("code").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.pair_with(pc, code);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/unpair") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            if v.get("human").and_then(|x| x.as_bool()) != Some(true) {
                write_http(
                    stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return true;
            }
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.unpair_peer(name);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(stream, status, "application/json", &out.to_string());
        }
        ("GET", "/ctl/buffy-info") => {
            let dir = crate::buffy_ctl::loop_dir();
            let v = crate::buffy_ctl::info_for_cli(&dir);
            write_http(stream, 200, "application/json", &v.to_string());
        }
        ("POST", "/ctl/buffy-command") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return true;
            };
            let cmd = v
                .get("command")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim();
            if cmd.is_empty() {
                write_http(
                    stream,
                    400,
                    "application/json",
                    &err_json("missing command").to_string(),
                );
                return true;
            }
            if ctl.live.active() {
                // Live door: the app UI thread runs the command at once and
                // wakes this thread with the result. No loop-file polling.
                let started = std::time::Instant::now();
                let wait_ms = if matches!(
                    crate::buffy_ctl::parse_command(cmd),
                    crate::buffy_ctl::Command::State
                ) {
                    2500
                } else {
                    // Match the 3 s drive timeout: a tick scan can hold the UI
                    // thread for a second or two, and the command must still
                    // return its real result instead of a false timeout.
                    3000
                };
                match ctl
                    .live
                    .request(cmd, std::time::Duration::from_millis(wait_ms))
                {
                    Ok(reply) => {
                        if let Some(e) = reply.error {
                            write_http(stream, 503, "application/json", &err_json(&e).to_string());
                            return true;
                        }
                        let ms = started.elapsed().as_millis();
                        let out = json!({
                            "ok": reply.ok,
                            "result": reply.line,
                            "answer": reply.answer,
                            "ms": ms,
                            "live": true,
                        });
                        write_http(
                            stream,
                            if reply.ok { 200 } else { 400 },
                            "application/json",
                            &out.to_string(),
                        );
                    }
                    Err(e) => {
                        write_http(stream, 503, "application/json", &err_json(&e).to_string());
                    }
                }
                return true;
            }
            // `state` is read-only: never fall back to the loop-folder path,
            // which would write a command and a result.
            if matches!(
                crate::buffy_ctl::parse_command(cmd),
                crate::buffy_ctl::Command::State
            ) {
                write_http(
                    stream,
                    503,
                    "application/json",
                    &err_json("BuffDeck is still starting; try state again. Nothing changed.")
                        .to_string(),
                );
                return true;
            }
            // No live app handler yet (headless control or early boot): keep
            // the loop-folder path.
            let dir = crate::buffy_ctl::loop_dir();
            match crate::buffy_ctl::submit_and_wait_http(
                &dir,
                cmd,
                std::time::Duration::from_millis(1800),
            ) {
                Ok((line, answer)) => {
                    let ok = crate::buffy_ctl::result_ok(&line);
                    let out = json!({"ok": ok, "result": line, "answer": answer});
                    write_http(
                        stream,
                        if ok { 200 } else { 400 },
                        "application/json",
                        &out.to_string(),
                    );
                }
                Err(e) => {
                    write_http(stream, 400, "application/json", &err_json(&e).to_string());
                }
            }
        }
        ("GET", "/ctl/agent/view") => {
            let section = query_param(&req.query, "section");
            let dir = crate::buffy_ctl::loop_dir();
            let (status, body) = crate::buffy_agent::http_view(&dir, section.as_deref());
            write_http(stream, status, "application/json", &body);
        }
        ("POST", "/ctl/agent/do") => {
            let dir = crate::buffy_ctl::loop_dir();
            let (status, body) = crate::buffy_agent::http_do(&dir, &req.body);
            write_http(stream, status, "application/json", &body);
        }
        _ => return false,
    }
    true
}
