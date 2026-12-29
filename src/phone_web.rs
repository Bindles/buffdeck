//! Phone web door: one tiny embedded page on the home LAN for the iPhone.
//!
//! One HTTP listener bound to this PC's LAN address only (never 0.0.0.0).
//! - `GET /?t=<token>`  : the page (token check)
//! - `GET /state?t=<token>` : the text from `buffy ctl state`
//! - `GET /pcs?t=<token>`   : one readable block per PC (same STALE rule)
//! - `POST /cmd?t=<token>`  : one typed command line, same parser and same
//!   door as `buffy ctl <command>`; the reply is the plain result line.
//!
//! The long random token lives in `<buffdeck_home>/phone.env`. No CORS, no
//! service worker, no SSE, no WebSocket, no file browsing, no shell.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use tiny_http::{Header, Method, Response, Server};

/// Default LAN port for the phone page.
pub const DEFAULT_PORT: u16 = 8792;
/// One command line, no more.
const MAX_CMD_BYTES: usize = 512;
#[cfg_attr(not(windows), allow(dead_code))]
const FIREWALL_RULE: &str = "BuffDeck Phone Web";
#[cfg_attr(not(windows), allow(dead_code))]
const FIREWALL_BLOCK_RULE: &str = "BuffDeck Phone Web Block";

/// Running phone web door: the ready link for the PC and its bound address.
#[derive(Clone, Debug)]
pub struct PhoneWeb {
    pub link: String,
}

fn env_path() -> PathBuf {
    crate::config::buffdeck_home().join("phone.env")
}

fn read_env() -> (String, u16) {
    let text = fs::read_to_string(env_path()).unwrap_or_default();
    let mut token = String::new();
    let mut port = 0u16;
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("BUFFDECK_PHONE_TOKEN=") {
            token = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("BUFFDECK_PHONE_PORT=") {
            port = v.trim().parse::<u16>().unwrap_or(0);
        }
    }
    (token, port)
}

/// Long random token (64 hex chars) from OS-seeded SipHash keys.
fn new_token() -> String {
    let mut out = String::with_capacity(64);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    for i in 0..4u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u64(now);
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Load the token and port from `<buffdeck_home>/phone.env`; create the file
/// with a fresh long token on first use. `BUFFDECK_PHONE_PORT` overrides the
/// port for this run only.
fn ensure_config() -> (String, u16) {
    let (mut token, mut port) = read_env();
    let mut changed = false;
    if token.len() < 32 {
        token = new_token();
        changed = true;
    }
    if port == 0 {
        port = DEFAULT_PORT;
        changed = true;
    }
    if changed {
        let dir = crate::config::buffdeck_home();
        let _ = fs::create_dir_all(&dir);
        let path = env_path();
        let text = format!(
            "BUFFDECK_PHONE_TOKEN={}\nBUFFDECK_PHONE_PORT={}\n",
            token, port
        );
        let _ = fs::write(&path, text);
        crate::platform::set_private(&path);
    }
    if let Ok(v) = std::env::var("BUFFDECK_PHONE_PORT")
        && let Ok(p) = v.trim().parse::<u16>()
        && p > 0
    {
        port = p;
    }
    (token, port)
}

fn token_ok(given: &str, want: &str) -> bool {
    let a = given.as_bytes();
    let b = want.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Split a request URL into path and query map.
fn split_url(url: &str) -> (&str, Vec<(String, String)>) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let mut pairs = Vec::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        pairs.push((percent_decode(k), percent_decode(v)));
    }
    (path, pairs)
}

fn query_token(pairs: &[(String, String)]) -> &str {
    pairs
        .iter()
        .find(|(k, _)| k == "t")
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

fn reply(request: tiny_http::Request, code: u16, kind: &str, body: &str) -> bool {
    let resp = Response::from_string(body)
        .with_status_code(code)
        .with_header(header("Content-Type", kind))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"))
        .with_header(header("Referrer-Policy", "no-referrer"));
    request.respond(resp).is_ok()
}

fn handle(mut request: tiny_http::Request, token: &str) {
    let method = request.method().clone();
    let (path, pairs) = {
        let url = request.url().to_string();
        let (p, q) = split_url(&url);
        (p.to_string(), q)
    };
    // Every route needs the token. Wrong or missing token: nothing useful.
    if !token_ok(query_token(&pairs), token) {
        reply(request, 403, "text/plain; charset=utf-8", "forbidden\n");
        return;
    }
    if method == Method::Get && path == "/" {
        reply(request, 200, "text/html; charset=utf-8", PAGE);
        return;
    }
    if method == Method::Get && path == "/state" {
        let dir = crate::buffy_ctl::loop_dir();
        let body = match crate::buffy_ctl::ensure_files(&dir) {
            Ok(()) => crate::buffy_ctl::state_brief(&dir),
            Err(e) => format!("fail: cannot prepare loop folder: {}\n", e),
        };
        reply(request, 200, "text/plain; charset=utf-8", &body);
        return;
    }
    if method == Method::Get && path == "/pcs" {
        let body = pcs_text(crate::util::now_ms());
        reply(request, 200, "text/plain; charset=utf-8", &body);
        return;
    }
    if method == Method::Post && path == "/cmd" {
        let mut body = String::new();
        let mut limited = request.as_reader().take(MAX_CMD_BYTES as u64 + 1);
        if limited.read_to_string(&mut body).is_err() {
            reply(
                request,
                400,
                "text/plain; charset=utf-8",
                "fail: body must be text\n",
            );
            return;
        }
        if body.len() > MAX_CMD_BYTES {
            reply(
                request,
                413,
                "text/plain; charset=utf-8",
                "fail: command is too long\n",
            );
            return;
        }
        let text = body.trim();
        if text.is_empty() {
            reply(
                request,
                400,
                "text/plain; charset=utf-8",
                "fail: type a command\n",
            );
            return;
        }
        if text.contains('\n') || text.contains('\r') {
            reply(
                request,
                400,
                "text/plain; charset=utf-8",
                "fail: one command per line\n",
            );
            return;
        }
        let dir = crate::buffy_ctl::loop_dir();
        let out = match crate::buffy_ctl::submit_checked(&dir, text, Duration::from_millis(900)) {
            Ok(line) => format!("{}\n", line),
            Err(e) => format!("{}\n", e),
        };
        reply(request, 200, "text/plain; charset=utf-8", &out);
        return;
    }
    reply(request, 404, "text/plain; charset=utf-8", "not found\n");
}

/// Same PC rows as the PC STATUS card, in plain text for the phone page.
fn pcs_text(now_ms: i64) -> String {
    let rows = crate::pc_status::live_hub(now_ms);
    crate::pc_status::phone_text(&rows)
}

/// Add the Private-only allow rule and the Public/Domain block rule for the
/// phone port (idempotent, Windows only, needs admin once; best effort).
#[cfg(windows)]
fn ensure_firewall(port: u16) {
    use std::ffi::OsStr;
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let port_s = port.to_string();
    let have = crate::platform::hidden_command(OsStr::new("netsh"))
        .args([
            "advfirewall",
            "firewall",
            "show",
            "rule",
            &format!("name={}", FIREWALL_RULE),
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !have {
        let allow = crate::platform::hidden_command(OsStr::new("netsh"))
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                &format!("name={}", FIREWALL_RULE),
                "dir=in",
                "action=allow",
                "protocol=TCP",
                &format!("localport={}", port_s),
                "profile=private",
                "remoteip=localsubnet",
                &format!("program={}", exe),
            ])
            .output();
        let block = crate::platform::hidden_command(OsStr::new("netsh"))
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                &format!("name={}", FIREWALL_BLOCK_RULE),
                "dir=in",
                "action=block",
                "protocol=TCP",
                &format!("localport={}", port_s),
                "profile=public,domain",
            ])
            .output();
        match (allow, block) {
            (Ok(a), Ok(b)) if a.status.success() && b.status.success() => {
                crate::log::log_line(
                    crate::log::Level::Info,
                    "phone",
                    &format!("firewall rules added for TCP {}", port_s),
                );
            }
            _ => {
                crate::log::log_line(
                    crate::log::Level::Info,
                    "phone",
                    &format!(
                        "firewall rules for TCP {} need admin once (run BuffDeck as admin or add them with netsh)",
                        port_s
                    ),
                );
            }
        }
    }
}

#[cfg(not(windows))]
fn ensure_firewall(_port: u16) {}

/// Exact firewall command to allow the phone port on the private LAN only.
pub fn firewall_rule_command(port: u16, exe: &str) -> String {
    format!(
        "netsh advfirewall firewall add rule name=\"{}\" dir=in action=allow protocol=TCP localport={} profile=private remoteip=localsubnet program=\"{}\"",
        FIREWALL_RULE, port, exe
    )
}

/// Clear message printed when the phone port answers nothing on the LAN
/// address (normally a Windows Firewall block).
pub fn blocked_message(addr: SocketAddr, exe: &str) -> String {
    format!(
        "BuffDeck phone: port {} is blocked (no local answer on {}). Allow inbound TCP {} on Private for LocalSubnet with this rule in an Administrator PowerShell: {}",
        addr.port(),
        addr,
        addr.port(),
        firewall_rule_command(addr.port(), exe)
    )
}

/// True when a local TCP connection to the bound phone address succeeds.
fn port_reachable(addr: SocketAddr) -> bool {
    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(700)).is_ok()
}

/// Start the phone web door. Returns `None` when there is no LAN address or
/// the port cannot be bound.
pub fn start() -> Option<PhoneWeb> {
    let (token, port) = ensure_config();
    let ip: IpAddr = crate::config::local_ip()?.parse().ok()?;
    if ip.is_loopback() || ip.is_unspecified() {
        return None;
    }
    let addr = SocketAddr::new(ip, port);
    let server = match Server::http(addr) {
        Ok(s) => s,
        Err(e) => {
            crate::log::log_line(
                crate::log::Level::Error,
                "phone",
                &format!("cannot bind {}: {}", addr, e),
            );
            return None;
        }
    };
    crate::log::log_line(
        crate::log::Level::Info,
        "phone",
        &format!("listening on {} (LAN only)", addr),
    );
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    thread::spawn(move || {
        ensure_firewall(port);
        if !port_reachable(addr) {
            let msg = blocked_message(addr, &exe);
            crate::log::log_line(crate::log::Level::Error, "phone", &msg);
            println!("{msg}");
        }
    });
    let token_t = token.clone();
    thread::spawn(move || {
        for request in server.incoming_requests() {
            let token = token_t.clone();
            thread::spawn(move || handle(request, &token));
        }
    });
    Some(PhoneWeb {
        link: format!("http://{}:{}/?t={}", ip, port, token),
    })
}

const PAGE: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-status-bar-style" content="black">
<meta name="apple-mobile-web-app-title" content="BuffDeck">
<meta name="theme-color" content="#0b0f0a">
<title>BuffDeck</title>
<style>
:root{color-scheme:dark}
*{box-sizing:border-box}
html,body{margin:0;background:#0b0f0a;color:#c8e6b0;font:15px/1.45 ui-monospace,SFMono-Regular,Menlo,monospace}
body{padding:calc(env(safe-area-inset-top) + 14px) 14px calc(env(safe-area-inset-bottom) + 20px);max-width:720px;margin:0 auto}
header{display:flex;align-items:center;gap:8px;margin-bottom:12px}
.dot{width:9px;height:9px;border-radius:50%;background:#8fd46a;box-shadow:0 0 8px #8fd46a}
h1{font-size:16px;font-weight:600;letter-spacing:.14em;margin:0;color:#9fe07a}
#stamp{margin-left:auto;font-size:11px;color:#6f8a63}
.card{background:#11160f;border:1px solid #24301f;border-radius:10px;padding:12px;margin-bottom:12px}
.label{font-size:11px;letter-spacing:.12em;color:#6f8a63;margin-bottom:6px}
pre{margin:0;white-space:pre-wrap;word-break:break-word;font:inherit;font-size:13px}
#pcsText{color:#d5efc0}
#stateText{color:#d5efc0}
form{display:flex;gap:8px}
input{flex:1;min-width:0;background:#0b0f0a;border:1px solid #2c3a26;border-radius:8px;color:#e6ffd6;font:inherit;padding:11px 12px;outline:none}
input:focus{border-color:#6fae54}
button{background:#1d2a17;border:1px solid #3d5731;border-radius:8px;color:#b9e89c;font:inherit;padding:11px 14px}
button:active{background:#2a3d21}
button:disabled{opacity:.45}
.quick{display:flex;flex-wrap:wrap;gap:8px}
.quick button{flex:1 1 auto;padding:9px 10px;font-size:13px}
#reply.ok{color:#9fe07a}
#reply.bad{color:#f08a7a}
.hidden{display:none}
</style>
</head>
<body>
<header><span class="dot"></span><h1>BUFFDECK</h1><span id="stamp"></span></header>
<section class="card"><div class="label">PC STATUS · LIVE SHARED HOME</div><pre id="pcsText">loading...</pre></section>
<section class="card"><div class="label">BUFFY</div><pre id="stateText">loading...</pre></section>
<form id="cmdForm" autocomplete="off">
<input id="cmd" name="cmd" type="text" placeholder="type a command" autocapitalize="none" autocorrect="off" spellcheck="false" enterkeyhint="send">
<button type="submit" id="send">Send</button>
</form>
<section id="replyCard" class="card hidden" style="margin-top:12px"><pre id="reply"></pre></section>
<section class="quick" style="margin-top:12px">
<button type="button" data-cmd="home">home</button>
<button type="button" data-cmd="board">board</button>
<button type="button" data-cmd="team">team</button>
<button type="button" data-cmd="needs">needs</button>
<button type="button" data-cmd="start next">start next</button>
</section>
<script>
(function(){
  var q = new URLSearchParams(location.search);
  var token = q.get('t') || '';
  if (token) { try { localStorage.setItem('bd_t', token); } catch (e) {} }
  else { try { token = localStorage.getItem('bd_t') || ''; } catch (e) {} }
  var stateEl = document.getElementById('stateText');
  var pcsEl = document.getElementById('pcsText');
  var stamp = document.getElementById('stamp');
  var replyEl = document.getElementById('reply');
  var replyCard = document.getElementById('replyCard');
  var form = document.getElementById('cmdForm');
  var input = document.getElementById('cmd');
  var send = document.getElementById('send');
  if (!token) { stateEl.textContent = 'Open the full link from the PC (it has the token).'; return; }
  var busy = false, timer = null;
  function showReply(text, ok) {
    replyCard.classList.remove('hidden');
    replyEl.textContent = text;
    replyEl.className = ok ? 'ok' : 'bad';
  }
  async function refresh() {
    if (busy) return;
    try {
      var r = await fetch('state?t=' + encodeURIComponent(token), {cache: 'no-store'});
      var text = await r.text();
      if (r.status === 403) { stateEl.textContent = 'Token refused. Open the full link from the PC.'; return; }
      if (!r.ok) throw new Error(text || ('HTTP ' + r.status));
      stateEl.textContent = text.replace(/\s+$/, '');
      var pr = await fetch('pcs?t=' + encodeURIComponent(token), {cache: 'no-store'});
      if (pr.status === 403) { pcsEl.textContent = 'Token refused. Open the full link from the PC.'; }
      else if (pr.ok) { pcsEl.textContent = (await pr.text()).replace(/\s+$/, ''); }
      stamp.textContent = 'updated ' + new Date().toLocaleTimeString([], {hour: '2-digit', minute: '2-digit', second: '2-digit'});
    } catch (e) {
      stateEl.textContent = 'Cannot reach BuffDeck on the PC.\n' + (e && e.message ? e.message : e);
    }
  }
  function schedule() {
    clearInterval(timer);
    timer = null;
    if (document.visibilityState === 'visible') {
      refresh();
      timer = setInterval(refresh, 2500);
    }
  }
  document.addEventListener('visibilitychange', schedule);
  window.addEventListener('pageshow', schedule);
  window.addEventListener('focus', schedule);
  async function sendCmd(text) {
    if (!text || busy) return;
    busy = true; send.disabled = true;
    try {
      var r = await fetch('cmd?t=' + encodeURIComponent(token), {method: 'POST', headers: {'Content-Type': 'text/plain'}, body: text, cache: 'no-store'});
      var out = await r.text();
      if (r.status === 403) { showReply('Token refused.', false); }
      else {
        var ok = /^\s*-\s+\S+\s+\|\s+[^|]+\|\s+ok[:\s]/.test(out) || /^ok[:\s]/.test(out.trim());
        showReply(out.replace(/\s+$/, ''), ok);
        if (ok) input.value = '';
      }
    } catch (e) {
      showReply('Cannot reach BuffDeck: ' + (e && e.message ? e.message : e), false);
    }
    busy = false; send.disabled = false;
    refresh();
  }
  form.addEventListener('submit', function(ev) {
    ev.preventDefault();
    sendCmd(input.value.trim());
  });
  document.querySelectorAll('[data-cmd]').forEach(function(b) {
    b.addEventListener('click', function() {
      input.value = b.getAttribute('data-cmd');
      sendCmd(input.value);
    });
  });
  schedule();
})();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_compare_and_urls_split() {
        assert!(token_ok("abc", "abc"));
        assert!(!token_ok("abc", "abd"));
        assert!(!token_ok("", "abc"));
        let (path, pairs) = split_url("/state?t=ab%20c&x=1");
        assert_eq!(path, "/state");
        assert_eq!(query_token(&pairs), "ab c");
        let (path, pairs) = split_url("/");
        assert_eq!(path, "/");
        assert_eq!(query_token(&pairs), "");
    }

    #[test]
    fn page_shows_pc_status_with_same_rule() {
        assert!(PAGE.contains("PC STATUS"));
        assert!(PAGE.contains("pcsText"));
        assert!(PAGE.contains("pcs?t="));
    }

    #[test]
    fn new_tokens_are_long_and_unique() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn blocked_message_prints_the_exact_private_lan_firewall_rule() {
        let addr: SocketAddr = "10.0.0.184:8792".parse().unwrap();
        let exe =
            r"C:\Users\B1NDL\OneDrive\Documents\ChatGPT\system\fleet\target\release\buffdeck.exe";
        let msg = blocked_message(addr, exe);
        assert!(msg.contains("port 8792 is blocked"), "{}", msg);
        assert!(
            msg.contains("Allow inbound TCP 8792 on Private for LocalSubnet"),
            "{}",
            msg
        );
        assert!(msg.contains("Administrator PowerShell"), "{}", msg);
        let rule = firewall_rule_command(8792, exe);
        assert!(rule.contains("name=\"BuffDeck Phone Web\""), "{}", rule);
        assert!(rule.contains("dir=in action=allow"), "{}", rule);
        assert!(rule.contains("protocol=TCP localport=8792"), "{}", rule);
        assert!(
            rule.contains("profile=private remoteip=localsubnet"),
            "{}",
            rule
        );
        assert!(rule.contains(&format!("program=\"{}\"", exe)), "{}", rule);
    }

    #[test]
    fn port_reachable_is_true_for_a_bound_port_and_false_when_closed() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        assert!(port_reachable(addr));
        drop(listener);
        assert!(!port_reachable(addr));
    }
}
