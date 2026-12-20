use super::*;
use crate::config::{self, MAX_PROFILES};
use crate::mailbox::{self};
use crate::peers;
use crate::util::now_ms;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

// ------------------------------------------------------------------ HTTP plumbing

pub struct HttpRequest {
    pub method: String,
    /// Path without the query string.
    pub path: String,
    /// Raw query string (without `?`).
    pub query: String,
    pub headers: HashMap<String, String>,
    pub body: String,
    /// Raw body bytes (for binary endpoints such as `/msg-file`).
    pub bytes: Vec<u8>,
}

pub(crate) fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Read one HTTP request (headers + Content-Length body). Returns `None` on error/timeout.
pub fn read_http_request(stream: &mut TcpStream, max_body: usize) -> Option<HttpRequest> {
    read_http_request_with(stream, &|_, _| max_body)
}

/// Like [`read_http_request`], with a body limit that can depend on the request
/// path and headers (for example `/msg-file` allows one 25 MB file).
pub fn read_http_request_with(
    stream: &mut TcpStream,
    max_body: &dyn Fn(&str, &HashMap<String, String>) -> usize,
) -> Option<HttpRequest> {
    let mut raw: Vec<u8> = Vec::new();
    let mut buf = [0u8; 8192];
    let head_end;
    loop {
        if let Some(pos) = find_bytes(&raw, b"\r\n\r\n") {
            head_end = pos;
            break;
        }
        if raw.len() > 32 * 1024 {
            return None;
        }
        match stream.read(&mut buf) {
            Ok(0) => return None,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(_) => return None,
        }
    }
    let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (path_raw, query) = match target.split_once('?') {
        Some((p, q)) => (p, q.to_string()),
        None => (target, String::new()),
    };
    let path = path_raw.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if content_len > max_body(&path, &headers) {
        return None;
    }
    let body_start = head_end + 4;
    let mut body_bytes: Vec<u8> = raw[body_start..].to_vec();
    while body_bytes.len() < content_len {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => body_bytes.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
    }
    body_bytes.truncate(content_len);
    Some(HttpRequest {
        method,
        path,
        query,
        headers,
        body: String::from_utf8_lossy(&body_bytes).to_string(),
        bytes: body_bytes,
    })
}

pub fn write_http(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n{}",
        status,
        reason,
        content_type,
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

/// Plain HTTP POST with a JSON body and optional extra headers; returns the status
/// code and body of any HTTP reply.
pub(crate) fn http_post_headers(
    url: &str,
    body: &str,
    timeout_ms: u64,
    headers: &[(&str, String)],
) -> Result<(u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// addresses are supported".to_string())?;
    let (hostport, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{}", p)),
        None => (rest, "/".to_string()),
    };
    let addr = hostport
        .to_socket_addrs()
        .map_err(|e| format!("resolve: {}", e))?
        .next()
        .ok_or_else(|| "cannot resolve".to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1500))
        .map_err(|e| format!("connect: {}", e))?;
    let wait = Duration::from_millis(timeout_ms.clamp(500, 30_000));
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let mut extra = String::new();
    for (name, value) in headers {
        let clean: String = value
            .chars()
            .filter(|c| c.is_ascii_graphic())
            .take(256)
            .collect();
        extra.push_str(&format!("{}: {}\r\n", name, clean));
    }
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: BuffDeck/{}\r\nContent-Type: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        path,
        hostport,
        config::VERSION,
        extra,
        body.len(),
        body
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("read: {}", e))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response".to_string())?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status == 0 {
        return Err(format!(
            "peer returned {}",
            head.lines().next().unwrap_or("an error")
        ));
    }
    Ok((status, b.trim().to_string()))
}

/// Sign and POST raw bytes to a paired peer (used by `/msg-file` uploads).
pub(crate) fn signed_post_bytes(
    url: &str,
    body: &[u8],
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<(u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "only http:// addresses are supported".to_string())?;
    let (hostport, path_q) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{}", p)),
        None => (rest, "/".to_string()),
    };
    let path = path_q.split('?').next().unwrap_or("/").to_string();
    let addr = hostport
        .to_socket_addrs()
        .map_err(|e| format!("resolve: {}", e))?
        .next()
        .ok_or_else(|| "cannot resolve".to_string())?;
    let list = peers::load_peers();
    let Some(record) = peers::find_peer(&list, peer) else {
        return Err(format!("{} is not paired", peer.trim()));
    };
    let Some(key) = peers::peer_key(record) else {
        return Err(format!("{} has no valid paired key", peer.trim()));
    };
    let ts = now_ms();
    let nonce: String = peers::random_bytes(16)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();
    let sig = peers::sign(&key, "POST", &path, ts, &nonce, body);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1500))
        .map_err(|e| format!("connect: {}", e))?;
    let wait = Duration::from_millis(timeout_ms.clamp(500, 30_000));
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: BuffDeck/{}\r\nContent-Type: application/octet-stream\r\nX-BuffDeck-Peer: {}\r\nX-BuffDeck-Ts: {}\r\nX-BuffDeck-Nonce: {}\r\nX-BuffDeck-Sig: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        path_q,
        hostport,
        config::VERSION,
        sender,
        ts,
        nonce,
        sig,
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .map_err(|e| format!("write: {}", e))?;
    stream
        .write_all(body)
        .map_err(|e| format!("write: {}", e))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("read: {}", e))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, b) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response".to_string())?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if status == 0 {
        return Err("peer returned an error".to_string());
    }
    Ok((status, b.trim().to_string()))
}

/// Unsigned JSON POST (used only for `/pair/complete`, which exchanges the pairing secret).
pub(crate) fn post_json_plain(
    url: &str,
    body: &str,
    timeout_ms: u64,
) -> Result<(u16, String), String> {
    http_post_headers(url, body, timeout_ms, &[])
}

/// Sign and POST a request to a paired peer: HMAC-SHA256 over method, path, timestamp,
/// nonce, and body, sent with `X-BuffDeck-Peer`, `X-BuffDeck-Ts`, `X-BuffDeck-Nonce`,
/// and `X-BuffDeck-Sig`. `peer` is the recipient's paired name on this PC.
pub(crate) fn signed_post_status(
    url: &str,
    body: &str,
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<(u16, String), String> {
    let list = peers::load_peers();
    let Some(record) = peers::find_peer(&list, peer) else {
        return Err(format!("{} is not paired", peer.trim()));
    };
    let Some(key) = peers::peer_key(record) else {
        return Err(format!("{} has no valid paired key", peer.trim()));
    };
    let path = url
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once('/'))
        .map(|(_, p)| format!("/{}", p.split('?').next().unwrap_or(p)))
        .unwrap_or_else(|| "/".to_string());
    let ts = now_ms();
    let nonce = peers::random_bytes(16)
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>();
    let sig = peers::sign(&key, "POST", &path, ts, &nonce, body.as_bytes());
    let headers = [
        ("X-BuffDeck-Peer", sender.to_string()),
        ("X-BuffDeck-Ts", ts.to_string()),
        ("X-BuffDeck-Nonce", nonce),
        ("X-BuffDeck-Sig", sig),
    ];
    http_post_headers(url, body, timeout_ms, &headers)
}

pub(crate) fn signed_post_json(
    url: &str,
    body: &str,
    timeout_ms: u64,
    peer: &str,
    sender: &str,
) -> Result<String, String> {
    let (status, b) = signed_post_status(url, body, timeout_ms, peer, sender)?;
    if status != 200 {
        if let Ok(v) = serde_json::from_str::<Value>(&b)
            && let Some(e) = v.get("error").and_then(|e| e.as_str())
        {
            return Err(e.to_string());
        }
        return Err(format!("peer returned HTTP {}", status));
    }
    Ok(b)
}

pub(crate) fn handle_ctl_conn(ctl: Arc<Control>, mut stream: TcpStream) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(2500)));
    let Some(req) = read_http_request(&mut stream, 64 * 1024) else {
        return;
    };
    let auth = req.headers.get("x-buffdeck-token").map(|t| t.as_str()) == Some(ctl.token.as_str());
    if !auth {
        write_http(
            &mut stream,
            403,
            "application/json",
            r#"{"ok":false,"error":"bad token"}"#,
        );
        return;
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/ctl/targets") => {
            let text = ctl.targets_with_messages();
            write_http(&mut stream, 200, "text/plain; charset=utf-8", &text);
        }
        ("POST", "/ctl/open-folder") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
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
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/new-project") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let idea = v.get("idea").and_then(|x| x.as_str()).unwrap_or("");
            let full = v.get("full").and_then(|x| x.as_bool()).unwrap_or(false);
            let root = crate::project::projects_root();
            let out = new_project_response(&ctl, &root, name, idea, full);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/project-check") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let idea = v.get("idea").and_then(|x| x.as_str()).unwrap_or("");
            let root = crate::project::projects_root();
            let (status, out) = project_check_response(&root, name, idea);
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/open-projmap") => {
            let (status, out) = open_projmap_response();
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/send-to-pc") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let path = v
                .get("path")
                .or_else(|| v.get("folder"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let (status, out) = send_to_pc_response(path);
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/brain") => match brain_command_from_json(&req.body) {
            Ok(Some(cmd)) => {
                let out = ctl.request_brain_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(&mut stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.brain_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => status = json!({"ok": true, "enabled": false}),
                }
                write_http(&mut stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json(&e).to_string(),
                );
            }
        },
        ("POST", "/ctl/autonomy") => match autonomy_command_from_json(&req.body) {
            Ok(Some(cmd)) if cmd.get("action").and_then(|x| x.as_str()) == Some("goal") => {
                // Goal-to-project is synchronous so the CLI gets the new folder,
                // build, and plan-task ids (or a clear refusal) at once.
                let name = cmd.get("name").and_then(|x| x.as_str()).unwrap_or("");
                let goal = cmd.get("goal").and_then(|x| x.as_str()).unwrap_or("");
                let template = cmd.get("template").and_then(|x| x.as_str()).unwrap_or("");
                let out = if template.trim().is_empty() {
                    ctl.handle_goal_project(name, goal)
                } else {
                    ctl.handle_goal_project_template(name, goal, template)
                };
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(&mut stream, status, "application/json", &out.to_string());
            }
            Ok(Some(cmd)) => {
                let out = ctl.request_autonomy_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(&mut stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.autonomy_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => {
                        status = json!({
                            "ok": true,
                            "on": false,
                            "ready": false,
                            "last_action": "BuffDeck is starting"
                        });
                    }
                }
                write_http(&mut stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json(&e).to_string(),
                );
            }
        },
        ("POST", "/ctl/queue") => match queue_command_from_json(&req.body) {
            Ok(Some(cmd)) => {
                let out = ctl.request_queue_command(cmd);
                let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    200
                } else {
                    400
                };
                write_http(&mut stream, status, "application/json", &out.to_string());
            }
            Ok(None) => {
                let mut status = ctl.queue_status();
                match status.as_object_mut() {
                    Some(obj) => {
                        obj.insert("ok".into(), json!(true));
                    }
                    None => status = json!({"ok": true, "enabled": false, "tabs": []}),
                }
                write_http(&mut stream, 200, "application/json", &status.to_string());
            }
            Err(e) => {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json(&e).to_string(),
                );
            }
        },
        ("POST", "/ctl/send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let wait = v.get("wait").and_then(|x| x.as_bool()).unwrap_or(false);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(DEFAULT_TIMEOUT_SECS * 1000);
            let hold_ms = v
                .get("hold_ms")
                .and_then(|x| x.as_i64())
                .filter(|h| *h > 0)
                .unwrap_or(mailbox::DEFAULT_HOLD_MS);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            // Extra chat tab identity (set by BuffDeck for CLI tabs).
            let from_tab = v
                .get("from_tab")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|t| *t < crate::config::MAX_CHAT_TABS)
                .filter(|t| from_slot.is_some_and(|s| crate::config::tab_account(*t) == s))
                .filter(|t| !crate::config::is_primary_tab(*t));
            let with_context = v
                .get("with_context")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let new_thread = v
                .get("new_thread")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let thread_id = v
                .get("thread_id")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            let broadcast_id = v
                .get("broadcast_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let files: Vec<std::path::PathBuf> = v
                .get("files")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| f.as_str())
                        .map(std::path::PathBuf::from)
                        .collect()
                })
                .unwrap_or_default();
            let opts = SendOptions {
                thread_id,
                broadcast_id,
                new_thread,
                with_context,
                ui_origin: false,
                files,
                from_tab,
            };
            let out = ctl.handle_send_ext(to, text, from_slot, wait, timeout_ms, hold_ms, &opts);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/followup") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let wait = v.get("wait").and_then(|x| x.as_bool()).unwrap_or(false);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(DEFAULT_TIMEOUT_SECS * 1000);
            let hold_ms = v
                .get("hold_ms")
                .and_then(|x| x.as_i64())
                .filter(|h| *h > 0)
                .unwrap_or(mailbox::DEFAULT_HOLD_MS);
            let with_context = v
                .get("with_context")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_followup(
                id,
                text,
                from_slot,
                wait,
                timeout_ms,
                hold_ms,
                with_context,
                false,
            );
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/thread") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            match ctl.thread_text(id) {
                Some(text) => {
                    write_http(&mut stream, 200, "text/plain; charset=utf-8", &text);
                }
                None => {
                    let out = err_json(&format!("unknown thread #{}", id.trim()));
                    write_http(&mut stream, 404, "application/json", &out.to_string());
                }
            }
        }
        ("POST", "/ctl/clear-log") => {
            let n = ctl.clear_resolved_log();
            let out = json!({"ok": true, "cleared": n});
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/reply") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_local_reply(id, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/cancel") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_cancel(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/send-now") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_send_now(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/retry") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_retry(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mail-send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_mail_send(to, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mail-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let slot = v
                .get("slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let peek = v.get("peek").and_then(|x| x.as_bool()).unwrap_or(false);
            let out = ctl.handle_mail_read(slot, peek);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mail-status") => {
            let out = ctl.handle_mail_status();
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-post") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let topic = v.get("topic").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let from_agent = v.get("from_agent").and_then(|x| x.as_str());
            let out = ctl.handle_bus_post_from(topic, text, from_slot, from_agent);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/mesh-send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from = v.get("from").and_then(|x| x.as_str());
            let out = ctl.handle_mesh_send(to, text, from);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/worker-send") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let target = v.get("target").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_send(target, text, peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/worker-list") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_list(peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/worker-cancel") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let peer = v.get("peer").and_then(|x| x.as_str());
            let out = ctl.handle_worker_cancel(id, peer);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let topic = v.get("topic").and_then(|x| x.as_str());
            let since = v.get("since").and_then(|x| x.as_u64()).unwrap_or(0);
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_bus_read(topic, since, limit);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-wait") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let topic = v.get("topic").and_then(|x| x.as_str());
            let since = v.get("since").and_then(|x| x.as_u64()).unwrap_or(0);
            let timeout_ms = v
                .get("timeout_ms")
                .and_then(|x| x.as_u64())
                .unwrap_or(60_000)
                .min(900_000);
            let out = ctl.handle_bus_wait(topic, since, timeout_ms);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-status") => {
            let out = ctl.handle_bus_status();
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/bus-pull") => {
            let peer = serde_json::from_str::<Value>(&req.body)
                .ok()
                .and_then(|v| v.get("peer").and_then(|x| x.as_str()).map(String::from));
            let out = ctl.handle_bus_pull(peer.as_deref());
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/coord") => {
            let v = serde_json::from_str::<Value>(&req.body).unwrap_or(Value::Null);
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("status");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let ttl_ms = v.get("ttl_ms").and_then(|x| x.as_u64());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_coord(action, owner, ttl_ms, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claim") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let note = v.get("note").and_then(|x| x.as_str()).unwrap_or("");
            let ttl_ms = v.get("ttl_ms").and_then(|x| x.as_u64());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_claim_from(path, owner, note, ttl_ms, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claim-release") => {
            let v = serde_json::from_str::<Value>(&req.body).unwrap_or(Value::Null);
            let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let owner = v.get("owner").and_then(|x| x.as_str());
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_claim_release_from(path, owner, from_slot);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/claims") => {
            let out = ctl.handle_claims();
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-add") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let out = ctl.handle_memory_add(kind, project, text, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-read") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let project = v.get("project").and_then(|x| x.as_str());
            let kind = v.get("kind").and_then(|x| x.as_str());
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_memory_read(project, kind, limit);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-search") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let query = v.get("query").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str());
            let limit = v.get("limit").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let out = ctl.handle_memory_search(query, project, limit);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-rm") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_memory_remove(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/memory-prune") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let kind = v.get("kind").and_then(|x| x.as_str());
            let keep = v.get("keep").and_then(|x| x.as_u64()).unwrap_or(50) as usize;
            let out = ctl.handle_memory_prune(kind, keep);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-add") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
            let detail = v.get("detail").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let priority = v
                .get("priority")
                .and_then(|x| x.as_str())
                .unwrap_or("normal");
            let build_id = v.get("build_id").and_then(|x| x.as_str()).unwrap_or("");
            let stage = v.get("stage").and_then(|x| x.as_str()).unwrap_or("");
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let after = v.get("after").and_then(|x| x.as_str()).unwrap_or("");
            let source = v.get("source").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_add_full(
                title, detail, project, from_slot, priority, build_id, stage, folder, verify,
                after, source,
            );
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-list") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let status = v.get("status").and_then(|x| x.as_str());
            let project = v.get("project").and_then(|x| x.as_str());
            let out = ctl.handle_task_list(status, project);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-next") => {
            let out = ctl.handle_task_next();
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-dispatch") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let to = v.get("to").and_then(|x| x.as_str());
            let out = ctl.handle_task_dispatch(to);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-claim") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let account = v.get("account").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_claim(id, account);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-done") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let result = v.get("result").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_task_done_from(id, result, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-fail") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let result = v.get("result").and_then(|x| x.as_str()).unwrap_or("");
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize);
            let out = ctl.handle_task_fail_from(id, result, from_slot);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-reopen") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_reopen(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-rm") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_remove(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-board") => {
            let out = handle_task_board_http(&ctl, &req.body);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/task-assign") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let worker = v.get("worker").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_task_assign(id, worker);
            let ok = out.get("ok").and_then(|b| b.as_bool()) == Some(true);
            let status = if ok {
                200
            } else if out.get("rate_limited").is_some() {
                429
            } else if out.get("forbidden").is_some() {
                403
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/goal-templates") => {
            let out = handle_goal_template_http(&ctl, &req.body);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-create") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
            let goal = v.get("goal").and_then(|x| x.as_str()).unwrap_or("");
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let project = v.get("project").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let rounds = v.get("rounds").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let review = v.get("review").and_then(|x| x.as_bool()).unwrap_or(true);
            let from_slot = v
                .get("from_slot")
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .filter(|n| *n < MAX_PROFILES);
            let template = v.get("template").and_then(|x| x.as_str()).unwrap_or("");
            let out = if template.trim().is_empty() {
                ctl.handle_build_create(
                    title, goal, folder, project, verify, rounds, review, from_slot,
                )
            } else {
                ctl.handle_build_from_template(
                    template, folder, title, project, goal, verify, rounds, review, from_slot,
                )
            };
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-list") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let status_filter = v.get("status").and_then(|x| x.as_str());
            let out = ctl.handle_build_list(status_filter);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-status") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_build_status(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-report") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_build_report(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-set") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_build_set(id, action);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/build-step") => {
            let v: Value = serde_json::from_str(&req.body).unwrap_or(Value::Null);
            let id = v.get("id").and_then(|x| x.as_str());
            let out = ctl.handle_build_step_for(id);
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-build") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let folder = v.get("folder").and_then(|x| x.as_str()).unwrap_or("");
            let verify = v.get("verify").and_then(|x| x.as_str()).unwrap_or("");
            let rounds = v.get("rounds").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let review = v.get("review").and_then(|x| x.as_bool()).unwrap_or(true);
            let out = ctl.handle_a2a_build(id, folder, verify, rounds, review);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-import") => {
            let out = ctl.handle_a2a_import();
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/a2a-publish") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.handle_a2a_publish(id);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/pair-show") => {
            if !human_request(&req.body) {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return;
            }
            let out = ctl.handle_pair_show();
            write_http(&mut stream, 200, "application/json", &out.to_string());
        }
        ("POST", "/ctl/pair-cancel") => {
            if !human_request(&req.body) {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return;
            }
            ctl.cancel_pairing();
            write_http(
                &mut stream,
                200,
                "application/json",
                &json!({"ok": true}).to_string(),
            );
        }
        ("POST", "/ctl/pair") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            if v.get("human").and_then(|x| x.as_bool()) != Some(true) {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return;
            }
            let pc = v.get("pc").and_then(|x| x.as_str()).unwrap_or("");
            let code = v.get("code").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.pair_with(pc, code);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/ctl/unpair") => {
            let Ok(v) = serde_json::from_str::<Value>(&req.body) else {
                write_http(
                    &mut stream,
                    400,
                    "application/json",
                    &err_json("bad JSON").to_string(),
                );
                return;
            };
            if v.get("human").and_then(|x| x.as_bool()) != Some(true) {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    &err_json(PAIRING_HUMAN_ONLY).to_string(),
                );
                return;
            }
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let out = ctl.unpair_peer(name);
            let status = if out.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                200
            } else {
                400
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        _ => write_http(
            &mut stream,
            404,
            "application/json",
            &err_json("not found").to_string(),
        ),
    }
}
