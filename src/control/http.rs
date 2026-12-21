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
pub use request::{HttpRequest, read_http_request, read_http_request_with};
pub use response::write_http;

// ------------------------------------------------------------------ HTTP plumbing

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
