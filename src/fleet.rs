use crate::config::{Profile, Settings, VERSION, hostname, machine_id};
use crate::history::ChatSummary;
use crate::stats::StatsSummary;
use crate::util::now_ms;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentBeat {
    pub name: String,
    pub template: String,
    pub is_sub: bool,
    pub state: String,
    pub steps_done: u32,
    pub context_tokens: u64,
    pub tool_count: u32,
    pub last_tool: Option<String>,
    pub task: String,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountSnapshot {
    pub slot: usize,
    pub name: String,
    pub email: Option<String>,
    pub logged_in: bool,
    pub live: bool,
    pub status: String,
    pub cwd: Option<String>,
    pub project: Option<String>,
    pub last_prompt: Option<String>,
    pub last_prompt_at: Option<i64>,
    pub last_activity_at: Option<i64>,
    pub context_tokens: Option<u64>,
    pub context_percent: Option<f32>,
    pub model: Option<String>,
    pub active_chat_id: Option<String>,
    pub active_chat_title: Option<String>,
    pub today_tokens: u64,
    pub today_tool_calls: u32,
    pub today_sessions: u32,
    pub agents: Vec<AgentBeat>,
}

/// Compact status of the Freebuff desktop app on a PC (sent with the fleet snapshot).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopSnapshot {
    pub email: String,
    pub projects: u32,
    pub threads: u32,
    pub today_threads: u32,
    pub working: bool,
    pub status: String,
    pub active_title: String,
    pub active_project: String,
    pub active_model: String,
    pub active_effort: String,
    pub updated_at: i64,
}

impl DesktopSnapshot {
    pub fn status_label(&self) -> String {
        if self.status.is_empty() {
            "IDLE".into()
        } else {
            self.status.to_uppercase()
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MachineSnapshot {
    pub machine_id: String,
    pub beacon_id: String,
    pub machine_name: String,
    pub hostname: String,
    pub version: String,
    pub updated_at: i64,
    pub accounts: Vec<AccountSnapshot>,
    pub total_today_tokens: u64,
    pub total_today_tools: u32,
    pub total_chats: u32,
    pub total_prompt_tokens: u64,
    pub working_count: u32,
    pub live_count: u32,
    pub desktop: Option<DesktopSnapshot>,
}

/// Live facts about one running CLI session, supplied by the app.
#[derive(Clone, Debug, Default)]
pub struct LiveSnapshot {
    pub working: bool,
    pub cwd: String,
    pub last_prompt: Option<String>,
    pub last_prompt_at: Option<i64>,
    pub last_activity_at: Option<i64>,
    pub context_tokens: Option<u64>,
    pub context_percent: Option<f32>,
    pub model: Option<String>,
    pub chat_id: Option<String>,
    pub chat_title: Option<String>,
    pub agents: Vec<AgentBeat>,
}

pub fn build_snapshot(
    settings: &Settings,
    profiles: &[Profile],
    chats: &[ChatSummary],
    stats: &StatsSummary,
    live: &[Option<LiveSnapshot>],
    desktop: Option<DesktopSnapshot>,
) -> MachineSnapshot {
    let mut accounts = Vec::new();
    let mut working_count = 0u32;
    let mut live_count = 0u32;
    for p in profiles {
        let live_slot = live.get(p.slot).and_then(|l| l.as_ref());
        let mut acc = AccountSnapshot {
            slot: p.slot,
            name: p.name.clone(),
            email: p.email.clone(),
            logged_in: p.logged_in,
            live: live_slot.is_some(),
            status: "offline".into(),
            today_tokens: 0,
            today_tool_calls: 0,
            today_sessions: 0,
            ..Default::default()
        };
        // History-derived "today" numbers for this account.
        let today = crate::util::local_today_key();
        for c in chats.iter().filter(|c| c.slot == p.slot) {
            let key = crate::util::day_key(if c.created_at > 0 {
                c.created_at
            } else {
                c.updated_at
            });
            if key == today {
                acc.today_tokens += c.prompt_tokens;
                acc.today_tool_calls += c.tool_calls;
                acc.today_sessions += 1;
            }
        }
        // Latest known activity from history when no live session.
        if let Some(last) = chats
            .iter()
            .filter(|c| c.slot == p.slot)
            .max_by_key(|c| c.updated_at)
        {
            acc.last_prompt = Some(last.last_prompt.clone()).filter(|s| !s.is_empty());
            acc.last_prompt_at = Some(if last.updated_at > 0 {
                last.updated_at
            } else {
                last.created_at
            });
            acc.last_activity_at = Some(last.updated_at);
            acc.project = Some(crate::stats::shorten_path(
                if last.project_root.is_empty() {
                    &last.project
                } else {
                    &last.project_root
                },
            ));
            acc.active_chat_id = Some(last.chat_id.clone());
            acc.active_chat_title = Some(last.title.clone());
            if last.context_tokens > 0 {
                acc.context_tokens = Some(last.context_tokens);
            }
        }
        if let Some(l) = live_slot {
            live_count += 1;
            acc.live = true;
            acc.status = if l.working {
                "working".into()
            } else {
                "idle".into()
            };
            if l.working {
                working_count += 1;
            }
            acc.cwd = Some(l.cwd.clone());
            acc.project = Some(crate::stats::shorten_path(&l.cwd));
            if l.last_prompt.is_some() {
                acc.last_prompt = l.last_prompt.clone();
            }
            if l.last_prompt_at.is_some() {
                acc.last_prompt_at = l.last_prompt_at;
            }
            if l.last_activity_at.is_some() {
                acc.last_activity_at = l.last_activity_at;
            }
            if l.context_tokens.is_some() {
                acc.context_tokens = l.context_tokens;
            }
            if l.context_percent.is_some() {
                acc.context_percent = l.context_percent;
            }
            if l.model.is_some() {
                acc.model = l.model.clone();
            }
            if l.chat_id.is_some() {
                acc.active_chat_id = l.chat_id.clone();
            }
            if l.chat_title.is_some() {
                acc.active_chat_title = l.chat_title.clone();
            }
            acc.agents = l.agents.clone();
        } else if p.logged_in {
            acc.status = if acc
                .last_activity_at
                .map(|t| now_ms() - t < 86_400_000)
                .unwrap_or(false)
            {
                "idle".into()
            } else {
                "offline".into()
            };
        }
        accounts.push(acc);
    }
    let total_today_tokens = accounts.iter().map(|a| a.today_tokens).sum();
    let total_today_tools = accounts.iter().map(|a| a.today_tool_calls).sum();
    let mut snap = MachineSnapshot {
        machine_id: machine_id(),
        beacon_id: crate::config::beacon_id(),
        machine_name: if settings.machine_name.trim().is_empty() {
            hostname()
        } else {
            settings.machine_name.clone()
        },
        hostname: hostname(),
        version: VERSION.into(),
        updated_at: now_ms(),
        accounts,
        total_today_tokens,
        total_today_tools,
        total_chats: stats.chats,
        total_prompt_tokens: stats.prompt_tokens,
        working_count,
        live_count,
        desktop,
    };
    if settings.hide_fleet_prompts {
        hide_prompts(&mut snap);
    }
    snap
}

/// Clear prompts, chat titles, and agent tasks from a snapshot (privacy switch
/// `hide_fleet_prompts`). Projects, folders, counts, and status stay visible.
pub fn hide_prompts(snap: &mut MachineSnapshot) {
    for acc in &mut snap.accounts {
        acc.last_prompt = None;
        acc.active_chat_title = None;
        for agent in &mut acc.agents {
            agent.task.clear();
            agent.last_tool = None;
        }
    }
    if let Some(d) = &mut snap.desktop {
        d.active_title.clear();
    }
}

/// Tiny HTTP server on the LAN: publishes this PC's fleet snapshot and receives
/// agent messages from other BuffDeck PCs.
pub struct FleetServer {
    snapshot: Arc<Mutex<String>>,
    shutdown: Arc<AtomicBool>,
    local: Option<std::net::SocketAddr>,
}

impl FleetServer {
    pub fn start(
        port: u16,
        ctl: Option<Arc<crate::control::Control>>,
    ) -> Result<FleetServer, String> {
        let listener = TcpListener::bind(("0.0.0.0", port))
            .map_err(|e| format!("cannot listen on port {}: {}", port, e))?;
        Self::serve(listener, ctl)
    }

    pub(crate) fn serve(
        listener: TcpListener,
        ctl: Option<Arc<crate::control::Control>>,
    ) -> Result<FleetServer, String> {
        listener
            .set_nonblocking(false)
            .map_err(|e| format!("listener: {}", e))?;
        let local = listener.local_addr().ok();
        let snapshot: Arc<Mutex<String>> = Arc::new(Mutex::new("{}".into()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let s_snap = snapshot.clone();
        let s_down = shutdown.clone();
        // Blocking accept: no 40 ms polling; Drop wakes it with a local connect.
        thread::spawn(move || {
            loop {
                match listener.accept() {
                    Ok((stream, addr)) => {
                        if s_down.load(Ordering::Relaxed) {
                            break;
                        }
                        let snap = s_snap.clone();
                        let ctl2 = ctl.clone();
                        let remote_ip = addr.ip().to_string();
                        thread::spawn(move || {
                            handle_fleet_conn(stream, remote_ip, snap, ctl2.clone());
                            if let Some(c) = ctl2 {
                                c.wake_tick();
                            }
                        });
                    }
                    Err(_) => {
                        if s_down.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });
        Ok(FleetServer {
            snapshot,
            shutdown,
            local,
        })
    }

    pub fn update(&self, snapshot: &MachineSnapshot) {
        if let Ok(mut g) = self.snapshot.lock() {
            *g = serde_json::to_string(snapshot).unwrap_or_else(|_| "{}".into());
        }
    }
}

fn handle_fleet_conn(
    mut stream: TcpStream,
    remote_ip: String,
    snap: Arc<Mutex<String>>,
    ctl: Option<Arc<crate::control::Control>>,
) {
    use crate::control::{read_http_request_with, write_http};
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(4000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(2500)));
    // `/msg-file` carries one raw file (up to 25 MB); every other endpoint is JSON.
    let limit = |path: &str, _headers: &std::collections::HashMap<String, String>| -> usize {
        if path == "/msg-file" {
            crate::attachments::MAX_FILE_BYTES as usize + 4096
        } else {
            64 * 1024
        }
    };
    let Some(req) = read_http_request_with(&mut stream, &limit) else {
        return;
    };
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/fleet") | ("GET", "/") => {
            let body = snap
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "{}".into());
            write_http(&mut stream, 200, "application/json", &body);
        }
        ("POST", "/msg-file") => {
            let (status, out) = match &ctl {
                Some(c) => c.handle_fleet_file(&req.query, &req.headers, &req.bytes),
                None => (
                    503,
                    serde_json::json!({"ok": false, "error": "messages are off on this PC"}),
                ),
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        ("POST", "/msg")
        | ("POST", "/msg-reply")
        | ("POST", "/mail")
        | ("POST", "/bus")
        | ("POST", "/bus-pull")
        | ("POST", "/task-assign")
        | ("POST", "/worker-send")
        | ("POST", "/worker-list")
        | ("POST", "/worker-cancel")
        | ("POST", "/fleet-pulse")
        | ("POST", "/workspace-index")
        | ("POST", "/ctl-action")
        | ("POST", "/pair/complete")
        | ("POST", "/pair/auto") => {
            // Require a JSON content type: a web page cannot send this cross-origin without
            // a CORS preflight, which this server never grants.
            let ct_ok = req
                .headers
                .get("content-type")
                .map(|v| {
                    v.trim()
                        .to_ascii_lowercase()
                        .starts_with("application/json")
                })
                .unwrap_or(false);
            if !ct_ok {
                write_http(
                    &mut stream,
                    403,
                    "application/json",
                    r#"{"ok":false,"error":"Content-Type must be application/json"}"#,
                );
                return;
            }
            let (status, out) = match &ctl {
                Some(c) if req.path == "/pair/complete" => c.handle_pair_complete(&req.body),
                Some(c) if req.path == "/pair/auto" => c.handle_pair_auto(&req.body, &remote_ip),
                Some(c) => c.handle_fleet_post(&req.path, &req.headers, &req.body),
                None => (
                    503,
                    serde_json::json!({"ok": false, "error": "messages are off on this PC"}),
                ),
            };
            write_http(&mut stream, status, "application/json", &out.to_string());
        }
        _ => write_http(
            &mut stream,
            404,
            "application/json",
            r#"{"ok":false,"error":"not found"}"#,
        ),
    }
}

impl Drop for FleetServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        // Unblock the blocking accept so the listener thread can exit.
        if let Some(addr) = self.local {
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(100));
        }
    }
}

#[derive(Clone, Debug)]
pub struct PeerState {
    pub addr: String,
    pub ok: bool,
    pub last_ok_ms: i64,
    pub error: Option<String>,
    pub snapshot: Option<MachineSnapshot>,
}

pub(crate) fn fetch_snapshot(addr: &str) -> Result<MachineSnapshot, String> {
    use std::net::ToSocketAddrs;
    let target = addr.trim();
    let sockaddr = target
        .to_socket_addrs()
        .map_err(|e| format!("resolve: {}", e))?
        .next()
        .ok_or_else(|| "cannot resolve".to_string())?;
    let mut stream = TcpStream::connect_timeout(&sockaddr, Duration::from_millis(700))
        .map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1100)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(700)));
    let req = format!(
        "GET /fleet HTTP/1.0\r\nHost: {}\r\nUser-Agent: BuffDeck/{}\r\n\r\n",
        target, VERSION
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "bad response".to_string())?;
    if !head.starts_with("HTTP/1.") {
        return Err("not an HTTP reply".into());
    }
    if !(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")) {
        return Err("peer returned an error".into());
    }
    serde_json::from_str::<MachineSnapshot>(body.trim()).map_err(|e| format!("bad JSON: {}", e))
}

/// UDP beacon sent by a PC that shares its fleet on the LAN.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Beacon {
    pub buffdeck: u32,
    pub beacon_id: String,
    pub machine_name: String,
    pub port: u16,
    pub version: String,
}

/// A PC found on the LAN and verified through its /fleet snapshot.
#[derive(Clone, Debug)]
pub struct DiscoveredPeer {
    pub beacon_id: String,
    pub machine_name: String,
    pub addr: String,
    pub last_seen_ms: i64,
}

/// What this PC announces on the LAN while fleet sharing is on.
#[derive(Clone, Debug)]
pub struct ShareInfo {
    pub beacon_id: String,
    pub machine_name: String,
    pub port: u16,
}

#[cfg(unix)]
fn bind_discovery_socket() -> Option<UdpSocket> {
    use std::os::fd::FromRawFd;
    if !crate::config::discovery_enabled() {
        return None;
    }
    let port = crate::config::discovery_port();
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0);
        if fd < 0 {
            return None;
        }
        let one: libc::c_int = 1;
        let one_ptr = &one as *const libc::c_int as *const libc::c_void;
        let one_len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
        libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_REUSEADDR, one_ptr, one_len);
        #[cfg(target_os = "linux")]
        libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_REUSEPORT, one_ptr, one_len);
        let mut addr: libc::sockaddr_in = std::mem::zeroed();
        addr.sin_family = libc::AF_INET as libc::sa_family_t;
        addr.sin_port = port.to_be();
        addr.sin_addr.s_addr = libc::INADDR_ANY;
        let rc = libc::bind(
            fd,
            &addr as *const libc::sockaddr_in as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        );
        if rc < 0 {
            libc::close(fd);
            return None;
        }
        Some(UdpSocket::from_raw_fd(fd))
    }
}

/// Windows: bind the discovery port with SO_REUSEADDR so several instances on
/// the same PC can listen (the same trick as SO_REUSEPORT on Linux).
#[cfg(not(unix))]
fn bind_discovery_socket() -> Option<UdpSocket> {
    if !crate::config::discovery_enabled() {
        return None;
    }
    let port = crate::config::discovery_port();
    let socket = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::DGRAM,
        Some(socket2::Protocol::UDP),
    )
    .ok()?;
    let _ = socket.set_reuse_address(true);
    let addr = std::net::SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    socket.bind(&addr.into()).ok()?;
    Some(socket.into())
}

fn subnet_broadcast(ip: Ipv4Addr) -> Ipv4Addr {
    let o = ip.octets();
    Ipv4Addr::new(o[0], o[1], o[2], 255)
}

fn discovery_loop(
    discovered: Arc<Mutex<Vec<DiscoveredPeer>>>,
    share: Arc<Mutex<Option<ShareInfo>>>,
    shutdown: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<crate::app::wake::AppWake>>>,
) {
    let Some(sock) = bind_discovery_socket() else {
        return;
    };
    let port = crate::config::discovery_port();
    // Blocking reads with a read timeout: packets wake the loop at once, an
    // idle network costs one timeout check every 1.5 s (400 ms while sharing).
    let _ = sock.set_nonblocking(false);
    let _ = sock.set_broadcast(true);
    let mut local_bcast = crate::config::local_ip()
        .and_then(|s| s.parse::<Ipv4Addr>().ok())
        .map(subnet_broadcast);
    let mut last_ip_check = now_ms();
    let mut buf = [0u8; 2048];
    let mut last_send = 0i64;
    // Unverified beacons we tried recently: (beacon id, attempt time). Keeps junk packets cheap.
    let mut tried: Vec<(String, i64)> = Vec::new();
    while !shutdown.load(Ordering::Relaxed) {
        let mut changed = false;
        let sharing = share.lock().map(|g| g.is_some()).unwrap_or(false);
        let wait_ms = if sharing { 400 } else { 1500 };
        let _ = sock.set_read_timeout(Some(Duration::from_millis(wait_ms)));
        let mut fresh: Vec<(Beacon, String)> = Vec::new();
        match sock.recv_from(&mut buf) {
            Ok((n, src)) => {
                if let Ok(mut b) = serde_json::from_slice::<Beacon>(&buf[..n])
                    && b.buffdeck == 1
                    && b.port != 0
                    && !b.beacon_id.is_empty()
                    && b.beacon_id.len() <= 128
                {
                    b.machine_name = b.machine_name.chars().take(64).collect();
                    let now = now_ms();
                    let addr = format!("{}:{}", src.ip(), b.port);
                    // Already known and verified at this address: just refresh it.
                    let mut known = false;
                    if let Ok(mut g) = discovered.lock()
                        && let Some(d) = g
                            .iter_mut()
                            .find(|d| d.beacon_id == b.beacon_id && d.addr == addr)
                    {
                        d.last_seen_ms = now;
                        if !b.machine_name.trim().is_empty() && d.machine_name != b.machine_name {
                            d.machine_name = b.machine_name.clone();
                            changed = true;
                        }
                        known = true;
                    }
                    if !known {
                        fresh.push((b, addr));
                    }
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => thread::sleep(Duration::from_millis(200)),
        }
        // Verify new beacons by asking that PC for its /fleet snapshot once. Only a real
        // BuffDeck PC that reports the same beacon id is remembered.
        let now = now_ms();
        tried.retain(|(_, t)| now - *t < 5000);
        for (b, addr) in fresh {
            if tried.len() >= 64 {
                break;
            }
            if tried.iter().any(|(id, _)| id == &b.beacon_id) {
                continue;
            }
            tried.push((b.beacon_id.clone(), now));
            let Ok(snap) = fetch_snapshot(&addr) else {
                continue;
            };
            if snap.beacon_id != b.beacon_id {
                continue;
            }
            let name: String = if !snap.machine_name.trim().is_empty() {
                snap.machine_name.chars().take(64).collect()
            } else {
                b.machine_name.clone()
            };
            if let Ok(mut g) = discovered.lock() {
                if let Some(d) = g.iter_mut().find(|d| d.beacon_id == b.beacon_id) {
                    if d.machine_name != name || d.addr != addr {
                        changed = true;
                    }
                    d.machine_name = name;
                    d.addr = addr;
                    d.last_seen_ms = now;
                } else if g.len() < 32 {
                    g.push(DiscoveredPeer {
                        beacon_id: b.beacon_id.clone(),
                        machine_name: name,
                        addr,
                        last_seen_ms: now,
                    });
                    changed = true;
                }
            }
        }
        let now = now_ms();
        if let Ok(mut g) = discovered.lock() {
            let before = g.len();
            g.retain(|d| now - d.last_seen_ms < 12_000);
            if g.len() != before {
                changed = true;
            }
        }
        if changed {
            notify_wake(&wake);
        }
        if now - last_ip_check > 30_000 {
            last_ip_check = now;
            local_bcast = crate::config::local_ip()
                .and_then(|s| s.parse::<Ipv4Addr>().ok())
                .map(subnet_broadcast);
        }
        if now - last_send > 1800 {
            last_send = now;
            let info = share.lock().ok().and_then(|g| g.clone());
            if let Some(info) = info {
                let beacon = Beacon {
                    buffdeck: 1,
                    beacon_id: info.beacon_id,
                    machine_name: info.machine_name,
                    port: info.port,
                    version: VERSION.into(),
                };
                if let Ok(bytes) = serde_json::to_vec(&beacon) {
                    let _ = sock.send_to(&bytes, ("255.255.255.255", port));
                    if let Some(bcast) = local_bcast {
                        let _ = sock.send_to(&bytes, (bcast, port));
                    }
                    // Loopback broadcast lets two BuffDeck windows on this PC find each other too.
                    let _ = sock.send_to(&bytes, ("127.255.255.255", port));
                }
            }
        }
    }
}

/// Polls all configured peers in the background and keeps the latest snapshots.
/// Also listens for LAN beacons so other BuffDeck PCs are found automatically.
pub struct PeerPoller {
    peers: Arc<Mutex<Vec<String>>>,
    states: Arc<Mutex<Vec<PeerState>>>,
    discovered: Arc<Mutex<Vec<DiscoveredPeer>>>,
    share: Arc<Mutex<Option<ShareInfo>>>,
    shutdown: Arc<AtomicBool>,
    wake: Arc<Mutex<Option<crate::app::wake::AppWake>>>,
}

/// Wake the app tick when a background peer poll or LAN discovery changed.
fn notify_wake(slot: &Arc<Mutex<Option<crate::app::wake::AppWake>>>) {
    let w = slot.lock().ok().and_then(|g| g.clone());
    if let Some(w) = w {
        w.notify_full();
    }
}

impl PeerPoller {
    pub fn start() -> Self {
        let peers: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let states: Arc<Mutex<Vec<PeerState>>> = Arc::new(Mutex::new(Vec::new()));
        let discovered: Arc<Mutex<Vec<DiscoveredPeer>>> = Arc::new(Mutex::new(Vec::new()));
        let share: Arc<Mutex<Option<ShareInfo>>> = Arc::new(Mutex::new(None));
        let shutdown = Arc::new(AtomicBool::new(false));
        let wake: Arc<Mutex<Option<crate::app::wake::AppWake>>> = Arc::new(Mutex::new(None));
        let t_disc = discovered.clone();
        let t_share = share.clone();
        let t_down_disc = shutdown.clone();
        let t_wake_disc = wake.clone();
        thread::spawn(move || discovery_loop(t_disc, t_share, t_down_disc, t_wake_disc));
        let t_peers = peers.clone();
        let t_states = states.clone();
        let t_down = shutdown.clone();
        let t_wake = wake.clone();
        thread::spawn(move || {
            while !t_down.load(Ordering::Relaxed) {
                let list = t_peers.lock().map(|g| g.clone()).unwrap_or_default();
                let prev = t_states.lock().map(|g| g.clone()).unwrap_or_default();
                let mut next: Vec<PeerState> = Vec::new();
                for addr in list {
                    let old = prev.iter().find(|p| p.addr == addr);
                    let now = now_ms();
                    match fetch_snapshot(&addr) {
                        Ok(snap) => next.push(PeerState {
                            addr,
                            ok: true,
                            last_ok_ms: now,
                            error: None,
                            snapshot: Some(snap),
                        }),
                        Err(e) => next.push(PeerState {
                            addr,
                            ok: false,
                            last_ok_ms: old.map(|o| o.last_ok_ms).unwrap_or(0),
                            error: Some(e),
                            snapshot: old.and_then(|o| o.snapshot.clone()),
                        }),
                    }
                }
                if let Ok(mut g) = t_states.lock() {
                    let changed = g.len() != next.len()
                        || g.iter()
                            .zip(next.iter())
                            .any(|(a, b)| a.addr != b.addr || a.ok != b.ok || a.error != b.error);
                    *g = next;
                    drop(g);
                    if changed {
                        notify_wake(&t_wake);
                    }
                }
                // One sleep per poll instead of 22 x 100 ms shutdown checks.
                thread::sleep(Duration::from_millis(2200));
            }
        });
        PeerPoller {
            peers,
            states,
            discovered,
            share,
            shutdown,
            wake,
        }
    }

    /// Wake handle for the UI tick when peer states or LAN discovery change.
    pub fn set_waker(&self, wake: crate::app::wake::AppWake) {
        if let Ok(mut g) = self.wake.lock() {
            *g = Some(wake);
        }
    }

    pub fn set_peers(&self, peers: Vec<String>) {
        if let Ok(mut g) = self.peers.lock() {
            *g = peers;
        }
    }

    /// Announce this PC on the LAN while sharing is on; `None` stops the beacon.
    pub fn set_share(&self, info: Option<ShareInfo>) {
        if let Ok(mut g) = self.share.lock() {
            *g = info;
        }
    }

    pub fn discovered(&self) -> Vec<DiscoveredPeer> {
        self.discovered
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn states(&self) -> Vec<PeerState> {
        self.states.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for PeerPoller {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_prompts_clears_prompts_titles_and_tasks() {
        let mut snap = MachineSnapshot {
            machine_name: "PC-A".into(),
            accounts: vec![AccountSnapshot {
                slot: 0,
                name: "Alpha".into(),
                live: true,
                status: "working".into(),
                cwd: Some("/home/u/work".into()),
                project: Some("work".into()),
                last_prompt: Some("secret prompt".into()),
                active_chat_title: Some("secret title".into()),
                agents: vec![AgentBeat {
                    name: "a".into(),
                    task: "secret task".into(),
                    last_tool: Some("bash".into()),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            desktop: Some(DesktopSnapshot {
                active_title: "secret desktop".into(),
                projects: 2,
                ..Default::default()
            }),
            ..Default::default()
        };
        hide_prompts(&mut snap);
        let acc = &snap.accounts[0];
        assert!(acc.last_prompt.is_none());
        assert!(acc.active_chat_title.is_none());
        assert!(acc.agents[0].task.is_empty());
        assert!(acc.agents[0].last_tool.is_none());
        assert!(snap.desktop.as_ref().unwrap().active_title.is_empty());
        assert_eq!(acc.project.as_deref(), Some("work"));
        assert_eq!(acc.status, "working");
        assert_eq!(acc.cwd.as_deref(), Some("/home/u/work"));
        assert_eq!(snap.desktop.as_ref().unwrap().projects, 2);
    }
}
