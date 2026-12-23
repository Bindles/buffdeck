use super::*;
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

mod client;
mod request;
mod response;
mod routes_build;
mod routes_bus;
mod routes_chat;
mod routes_local;
mod routes_state;

#[allow(unused_imports)]
pub(crate) use client::http_post_headers;
pub(crate) use client::{post_json_plain, signed_post_bytes, signed_post_json, signed_post_status};
#[allow(unused_imports)]
pub(crate) use request::find_bytes;
#[allow(unused_imports)]
pub use request::{HttpRequest, read_http_request, read_http_request_with};
pub(crate) use request::{ReadRequestError, read_http_request_limited};
pub use response::write_http;

// ------------------------------------------------------------------ HTTP plumbing

/// Largest body the loopback control server reads for general routes.
const CTL_MAX_BODY: usize = 64 * 1024;

pub(crate) fn handle_ctl_conn(ctl: Arc<Control>, mut stream: TcpStream) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(2500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(2500)));
    // `POST /ctl/agent/do` has its own smaller cap (the request carries one ctl
    // verb and its args, never a batch).
    let limit = |path: &str, _headers: &std::collections::HashMap<String, String>| -> usize {
        if path == "/ctl/agent/do" {
            crate::buffy_agent::AGENT_HTTP_MAX_BODY
        } else {
            CTL_MAX_BODY
        }
    };
    let req = match read_http_request_limited(&mut stream, &limit) {
        Ok(req) => req,
        Err(ReadRequestError::TooLarge { path, max }) => {
            let out = if path == "/ctl/agent/do" {
                serde_json::json!({
                    "ok": false,
                    "id": null,
                    "error": format!("request body is too large (max {} bytes)", max),
                    "hint": "call: buffdeck agent do <verb>",
                })
            } else {
                err_json(&format!("request body is too large (max {} bytes)", max))
            };
            write_http(&mut stream, 413, "application/json", &out.to_string());
            return;
        }
        Err(ReadRequestError::Bad) => return,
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
    if routes_local::handle(&ctl, &mut stream, &req)
        || routes_chat::handle(&ctl, &mut stream, &req)
        || routes_bus::handle(&ctl, &mut stream, &req)
        || routes_state::handle(&ctl, &mut stream, &req)
        || routes_build::handle(&ctl, &mut stream, &req)
    {
        return;
    }
    write_http(
        &mut stream,
        404,
        "application/json",
        &err_json("not found").to_string(),
    );
}
