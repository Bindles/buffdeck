//! Unit tests for the desktop pane.

use super::hypr::*;
use super::layout::*;
use super::ops::*;
use super::*;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;

const DECK: &str = "0x11";
const DESK: &str = "0x22";
const DESK2: &str = "0x23";
const TERM: &str = "0x33";
const FOOT: &str = "0x44";

fn pw(class: &str, ws: &str, rect: (f64, f64, f64, f64), floating: bool, addr: &str) -> Value {
    json!({
        "address": addr,
        "class": class,
        "workspace": {"id": 1, "name": ws},
        "at": [rect.0, rect.1],
        "size": [rect.2, rect.3],
        "floating": floating,
    })
}

fn deck_win(ws: &str, x: f64, w: f64) -> Value {
    pw(DECK_CLASS, ws, (x, 0.0, w, 1000.0), false, DECK)
}

fn desktop_win(ws: &str, x: f64, w: f64, floating: bool) -> Value {
    pw(DESKTOP_CLASS, ws, (x, 0.0, w, 1000.0), floating, DESK)
}

fn clients(list: Vec<Value>) -> String {
    Value::Array(list).to_string()
}

fn monitors(open: bool) -> String {
    let name = if open { STASH_WORKSPACE } else { "" };
    json!([{"name": "HDMI-A-1", "specialWorkspace": {"name": name}}]).to_string()
}

fn cfg() -> PaneConfig {
    PaneConfig {
        hyprctl: "hyprctl".into(),
        app: PathBuf::from("/nonexistent/freebuff.AppImage"),
        terminal: "foot".into(),
        ratio: DEFAULT_RATIO,
        launch_wait_ms: 500,
        poll_ms: 100,
    }
}

fn temp_app(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "buffdeck-pane-{tag}-{}.AppImage",
        std::process::id()
    ));
    std::fs::write(&p, b"").unwrap();
    p
}

#[derive(Default)]
struct FakeRunner {
    queries: RefCell<VecDeque<Result<String, String>>>,
    dispatches: RefCell<Vec<String>>,
    launches: RefCell<Vec<PathBuf>>,
    terminals: RefCell<Vec<(String, PathBuf)>>,
    sleeps: RefCell<Vec<u64>>,
    running: bool,
}

impl FakeRunner {
    fn new(queries: Vec<Result<String, String>>) -> Self {
        Self {
            queries: RefCell::new(queries.into()),
            ..Default::default()
        }
    }

    fn ok(queries: Vec<String>) -> Self {
        Self::new(queries.into_iter().map(Ok).collect())
    }

    fn dispatches(&self) -> Vec<String> {
        self.dispatches.borrow().clone()
    }

    fn remaining(&self) -> usize {
        self.queries.borrow().len()
    }

    fn sleep_count(&self) -> usize {
        self.sleeps.borrow().len()
    }
}

impl Runner for FakeRunner {
    fn query(&self, _args: &[&str]) -> Result<String, String> {
        self.queries
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| Err("fake runner: no scripted query left".into()))
    }

    fn dispatch(&self, expr: &str) -> Result<(), String> {
        self.dispatches.borrow_mut().push(expr.to_string());
        Ok(())
    }

    fn launch(&self, app: &Path) -> Result<(), String> {
        self.launches.borrow_mut().push(app.to_path_buf());
        Ok(())
    }

    fn launch_terminal(&self, bin: &str, cwd: &Path) -> Result<(), String> {
        self.terminals
            .borrow_mut()
            .push((bin.to_string(), cwd.to_path_buf()));
        Ok(())
    }

    fn desktop_process_running(&self) -> bool {
        self.running
    }

    fn sleep_ms(&self, ms: u64) {
        self.sleeps.borrow_mut().push(ms);
    }
}

#[test]
fn fallback_launches_once_without_hyprland() {
    let mut c = cfg();
    c.app = temp_app("fallback");
    let runner = FakeRunner::new(vec![Err("could not run hyprctl".into())]);
    let st = show_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Unavailable);
    assert_eq!(runner.launches.borrow().as_slice(), &[c.app.clone()]);
    assert!(st.message.contains("normal window"), "{}", st.message);
    assert!(runner.dispatches().is_empty());

    let mut running = FakeRunner::new(vec![Err("could not run hyprctl".into())]);
    running.running = true;
    let st = toggle_with(&running, &c).unwrap();
    assert_eq!(st.state, PaneState::Unavailable);
    assert!(running.launches.borrow().is_empty());
    assert!(st.message.contains("already running"), "{}", st.message);

    let mut c2 = cfg();
    c2.app = temp_app("fallback-toggle");
    let r = FakeRunner::new(vec![Err("could not run hyprctl".into())]);
    let st = toggle_with(&r, &c2).unwrap();
    assert_eq!(r.launches.borrow().as_slice(), &[c2.app.clone()]);
    assert!(st.message.contains("starting"), "{}", st.message);
    let _ = std::fs::remove_file(&c.app);
    let _ = std::fs::remove_file(&c2.app);
}

#[test]
fn desktop_cmdline_detection() {
    assert!(is_desktop_cmdline(
        "/home/x/.local/bin/freebuff.AppImage --user-data-dir=/home/x/.config/Freebuff"
    ));
    assert!(is_desktop_cmdline(
        "/tmp/.mount_freebuAbC12/freebuff --type=renderer --user-data-dir=/home/x/.config/Freebuff"
    ));
    assert!(!is_desktop_cmdline("/home/x/.config/manicode/freebuff"));
    assert!(!is_desktop_cmdline("./target/debug/buffdeck"));
}

#[test]
fn parse_clients_reads_live_shape() {
    let text = clients(vec![
        deck_win("1", 12.0, 1345.0),
        desktop_win("9", 195.0, 1706.0, true),
    ]);
    let wins = parse_clients(&text).unwrap();
    assert_eq!(wins.len(), 2);
    assert_eq!(wins[0].address, DECK);
    assert_eq!(wins[0].workspace, "1");
    assert_eq!(wins[0].w, 1345.0);
    assert_eq!(wins[1].x, 195.0);
    assert!(wins[1].floating);
    assert!(parse_clients("not json").is_err());
    assert!(parse_clients("{}").is_err());
    assert!(parse_clients("[]").unwrap().is_empty());
    // Entries without an address, class or workspace are skipped.
    let sparse = clients(vec![
        json!({"class": "foot"}),
        json!({"address": "0x1", "class": ""}),
    ]);
    assert!(parse_clients(&sparse).unwrap().is_empty());
    assert!(special_desktop_open_in(&monitors(true)));
    assert!(!special_desktop_open_in(&monitors(false)));
    assert!(!special_desktop_open_in("bad"));
}

#[test]
fn status_states_and_fields() {
    let c = cfg();
    let parse = |list| parse_clients(&clients(list)).unwrap();

    let beside = build_status(
        &c,
        &parse(vec![
            deck_win("1", 0.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
        ]),
    );
    assert_eq!(beside.state, PaneState::Beside);
    assert!(beside.desktop_running);
    assert!(beside.desktop_on_deck_workspace);
    assert_eq!(beside.deck_workspace.as_deref(), Some("1"));
    assert_eq!(beside.desktop_workspace.as_deref(), Some("1"));
    assert_eq!(beside.deck_addr.as_deref(), Some("0x11"));
    assert_eq!(beside.desktop_addr.as_deref(), Some("0x22"));
    assert!(!beside.floating);
    assert!(beside.message.contains("62% / 38%"), "{}", beside.message);
    assert!((beside.deck_share_pct.unwrap() - 62.0).abs() < 0.01);

    let separate = build_status(
        &c,
        &parse(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win("9", 195.0, 1706.0, true),
        ]),
    );
    assert_eq!(separate.state, PaneState::Separate);
    assert!(separate.desktop_running);
    assert!(!separate.desktop_on_deck_workspace);
    assert_eq!(separate.deck_workspace.as_deref(), Some("1"));
    assert_eq!(separate.desktop_workspace.as_deref(), Some("9"));
    assert!(separate.floating);
    assert!(separate.deck_share_pct.is_none());
    assert!(
        separate.message.contains("workspace 9"),
        "{}",
        separate.message
    );

    let stashed = build_status(
        &c,
        &parse(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win(STASH_WORKSPACE, 0.0, 800.0, false),
        ]),
    );
    assert_eq!(stashed.state, PaneState::Stashed);
    assert!(stashed.desktop_running);
    assert_eq!(stashed.desktop_workspace.as_deref(), Some(STASH_WORKSPACE));

    let closed = build_status(&c, &parse(vec![deck_win("1", 12.0, 1345.0)]));
    assert_eq!(closed.state, PaneState::Closed);
    assert!(!closed.desktop_running);
    assert_eq!(closed.desktop_addr, None);
    assert!(closed.message.contains("not running"), "{}", closed.message);

    let no_deck = build_status(&c, &parse(vec![desktop_win("9", 0.0, 800.0, true)]));
    assert_eq!(no_deck.state, PaneState::NoDeck);
    assert!(no_deck.desktop_running);
    assert_eq!(no_deck.deck_addr, None);
    assert_eq!(no_deck.desktop_workspace.as_deref(), Some("9"));

    // A floating desktop beside BuffDeck keeps the beside state but says to tile it.
    let floating_beside = build_status(
        &c,
        &parse(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win("1", 195.0, 1000.0, true),
        ]),
    );
    assert_eq!(floating_beside.state, PaneState::Beside);
    assert!(floating_beside.deck_share_pct.is_none());
    assert!(
        floating_beside.message.contains("floating"),
        "{}",
        floating_beside.message
    );
}

#[test]
fn beside_with_other_windows_reports_split_and_count() {
    let c = cfg();
    let text = clients(vec![
        deck_win("1", 12.0, 830.0),
        desktop_win("1", 850.0, 510.0, false),
        pw("foot", "1", (1370.0, 0.0, 500.0, 1000.0), false, "0x33"),
    ]);
    let st = build_status(&c, &parse_clients(&text).unwrap());
    assert_eq!(st.state, PaneState::Beside);
    assert!(
        st.message.contains("62% / 38% of their split"),
        "{}",
        st.message
    );
    assert!(
        st.message.contains("1 other tiled window"),
        "{}",
        st.message
    );
    // A floating extra window does not count as a tiled sibling.
    let text = clients(vec![
        deck_win("1", 0.0, 1240.0),
        desktop_win("1", 1252.0, 760.0, false),
        pw("foot", "1", (100.0, 100.0, 500.0, 500.0), true, "0x33"),
    ]);
    let st = build_status(&c, &parse_clients(&text).unwrap());
    assert!(st.message.contains("62% / 38%)"), "{}", st.message);
}

#[test]
fn splitratio_math_matches_dwindle() {
    let f = pane_fraction(DEFAULT_RATIO);
    assert!((f - 0.62).abs() < 1e-4, "fraction {f}");
    assert!((splitratio_value(true, f) - 1.24).abs() < 1e-3);
    assert!((splitratio_value(false, f) - 0.76).abs() < 1e-3);
    assert_eq!(
        layout_expr(splitratio_value(true, f)),
        "hl.dsp.layout(\"splitratio 1.2400 exact\")"
    );
    assert_eq!(
        layout_expr(splitratio_value(false, f)),
        "hl.dsp.layout(\"splitratio 0.7600 exact\")"
    );
    assert_eq!(
        layout_expr(splitratio_value(true, 1.0)),
        "hl.dsp.layout(\"splitratio 1.9000 exact\")"
    );
    assert_eq!(
        layout_expr(splitratio_value(false, 1.0)),
        "hl.dsp.layout(\"splitratio 0.1000 exact\")"
    );
}

#[test]
fn dispatch_expressions_use_lua_selectors() {
    assert_eq!(selector("0xabc"), "address:0xabc");
    assert_eq!(selector("abc"), "address:0xabc");
    assert_eq!(lua_str("a\"b\\c"), "\"a\\\"b\\\\c\"");
    assert_eq!(
        move_workspace_expr("0x22", "1"),
        "hl.dsp.window.move({ workspace = \"1\", window = \"address:0x22\", follow = false })"
    );
    assert_eq!(
        move_workspace_expr("0x22", STASH_WORKSPACE),
        "hl.dsp.window.move({ workspace = \"special:desktop\", window = \"address:0x22\", follow = false })"
    );
    assert_eq!(
        float_disable_expr("0x22"),
        "hl.dsp.window.float({ window = \"address:0x22\", action = \"disable\" })"
    );
    assert_eq!(
        focus_addr_expr("0x11"),
        "hl.dsp.focus({ window = \"address:0x11\" })"
    );
    assert_eq!(
        swap_addr_expr("0x22", "0x11"),
        "hl.dsp.window.swap({ window = \"address:0x22\", target = \"address:0x11\" })"
    );
    assert_eq!(
        toggle_special_expr(),
        "hl.dsp.workspace.toggle_special(\"desktop\")"
    );
}

#[test]
fn deck_is_first_checks_position() {
    let deck = parse_clients(&clients(vec![deck_win("1", 12.0, 1000.0)]))
        .unwrap()
        .remove(0);
    let right = parse_clients(&clients(vec![desktop_win("1", 1024.0, 600.0, false)]))
        .unwrap()
        .remove(0);
    let left = parse_clients(&clients(vec![desktop_win("1", 0.0, 600.0, false)]))
        .unwrap()
        .remove(0);
    assert!(deck_is_first(&deck, &right));
    assert!(!deck_is_first(&deck, &left));
}

#[test]
fn show_moves_stashed_desktop_beside_and_sets_split() {
    let c = cfg();
    let runner = FakeRunner::ok(vec![
        clients(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win(STASH_WORKSPACE, 0.0, 800.0, false),
        ]),
        clients(vec![
            deck_win("1", 12.0, 1000.0),
            desktop_win("1", 1012.0, 1000.0, false),
        ]),
        clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
        ]),
    ]);
    let st = show_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Beside);
    assert_eq!(runner.remaining(), 0);
    let d = runner.dispatches();
    assert_eq!(
        d,
        vec![
            focus_addr_expr(DECK),
            move_workspace_expr(DESK, "1"),
            focus_addr_expr(DESK),
            "hl.dsp.layout(\"splitratio 1.2400 exact\")".to_string(),
            focus_addr_expr(DECK),
        ]
    );
    assert!(st.message.contains("62% / 38%"), "{}", st.message);
    assert!((st.deck_share_pct.unwrap() - 62.0).abs() < 0.01);
}

#[test]
fn show_swaps_when_desktop_lands_left_of_deck() {
    let c = cfg();
    let runner = FakeRunner::ok(vec![
        clients(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win("9", 0.0, 800.0, false),
        ]),
        clients(vec![
            deck_win("1", 900.0, 600.0),
            desktop_win("1", 12.0, 900.0, false),
        ]),
        clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
        ]),
    ]);
    let st = show_with(&runner, &c).unwrap();
    let d = runner.dispatches();
    let swap = swap_addr_expr(DESK, DECK);
    let swap_i = d.iter().position(|x| *x == swap).expect("swap dispatch");
    let layout_i = d
        .iter()
        .position(|x| x.contains("splitratio"))
        .expect("splitratio dispatch");
    assert!(swap_i < layout_i, "{d:?}");
    assert_eq!(d[layout_i], "hl.dsp.layout(\"splitratio 1.2400 exact\")");
    assert_eq!(d[d.len() - 1], focus_addr_expr(DECK));
    assert_eq!(st.state, PaneState::Beside);
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn show_tiles_a_floating_desktop_beside_deck() {
    let c = cfg();
    let floating = clients(vec![
        deck_win("1", 12.0, 1345.0),
        desktop_win("1", 100.0, 900.0, true),
    ]);
    let runner = FakeRunner::ok(vec![
        floating.clone(), // initial status
        floating,         // loop read: still floating -> tile it
        clients(vec![
            deck_win("1", 12.0, 1000.0),
            desktop_win("1", 1012.0, 1000.0, false),
        ]),
        clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
        ]),
    ]);
    let st = show_with(&runner, &c).unwrap();
    let d = runner.dispatches();
    assert_eq!(
        d,
        vec![
            float_disable_expr(DESK),
            focus_addr_expr(DESK),
            "hl.dsp.layout(\"splitratio 1.2400 exact\")".to_string(),
            focus_addr_expr(DECK),
        ]
    );
    assert_eq!(st.state, PaneState::Beside);
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn show_launches_closed_desktop_waits_and_arranges() {
    let mut c = cfg();
    c.app = temp_app("launch");
    let runner = FakeRunner::ok(vec![
        clients(vec![
            deck_win("1", 12.0, 1345.0),
            pw("foot", "1", (1371.0, 0.0, 509.0, 1000.0), false, "0x33"),
        ]),
        clients(vec![deck_win("1", 12.0, 1345.0)]),
        clients(vec![
            deck_win("1", 12.0, 1345.0),
            desktop_win("9", 195.0, 1706.0, true),
        ]),
        clients(vec![
            deck_win("1", 12.0, 1000.0),
            desktop_win("1", 1012.0, 1000.0, true),
        ]),
        clients(vec![
            deck_win("1", 12.0, 1000.0),
            desktop_win("1", 1012.0, 1000.0, false),
        ]),
        clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
        ]),
    ]);
    let st = show_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Beside);
    assert_eq!(runner.remaining(), 0);
    assert_eq!(runner.launches.borrow().as_slice(), &[c.app.clone()]);
    assert_eq!(runner.sleeps.borrow().as_slice(), &[100, 100]);
    assert_eq!(
        runner.dispatches(),
        vec![
            focus_addr_expr(DECK),
            move_workspace_expr(DESK, "1"),
            float_disable_expr(DESK),
            focus_addr_expr(DESK),
            "hl.dsp.layout(\"splitratio 1.2400 exact\")".to_string(),
            focus_addr_expr(DECK),
        ]
    );
    let _ = std::fs::remove_file(&c.app);
}

#[test]
fn show_timeout_reports_still_starting() {
    let mut c = cfg();
    c.app = temp_app("timeout");
    c.launch_wait_ms = 300;
    c.poll_ms = 100;
    let closed = clients(vec![deck_win("1", 12.0, 1345.0)]);
    let runner = FakeRunner::ok(vec![closed.clone(), closed.clone(), closed.clone(), closed]);
    let st = show_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Closed);
    assert!(st.message.contains("is starting"), "{}", st.message);
    assert_eq!(runner.launches.borrow().len(), 1);
    assert!(runner.dispatches().is_empty());
    assert_eq!(runner.sleep_count(), 3);
    assert_eq!(runner.remaining(), 0);
    let _ = std::fs::remove_file(&c.app);
}

#[test]
fn show_without_app_or_deck_explains() {
    let c = cfg();
    let runner = FakeRunner::ok(vec![clients(vec![deck_win("1", 12.0, 1345.0)])]);
    let st = show_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Closed);
    assert!(st.message.contains("not found"), "{}", st.message);
    assert!(runner.launches.borrow().is_empty());
    assert!(runner.dispatches().is_empty());
    assert_eq!(runner.remaining(), 0);

    let runner = FakeRunner::ok(vec![clients(vec![desktop_win("9", 0.0, 800.0, true)])]);
    let st = show_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::NoDeck);
    assert!(
        st.message.contains("BuffDeck window not found"),
        "{}",
        st.message
    );
    assert!(runner.dispatches().is_empty());
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn stash_moves_desktop_to_special_and_closes_special_when_open() {
    let c = cfg();
    let beside = clients(vec![
        deck_win("1", 12.0, 1240.0),
        desktop_win("1", 1252.0, 760.0, false),
    ]);
    let stashed = clients(vec![
        deck_win("1", 12.0, 1240.0),
        desktop_win(STASH_WORKSPACE, 0.0, 800.0, false),
    ]);
    let stash_move = move_workspace_expr(DESK, STASH_WORKSPACE);

    // Special workspace was open: move, close it, focus BuffDeck.
    let runner = FakeRunner::ok(vec![beside.clone(), monitors(true), stashed.clone()]);
    let st = stash_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Stashed);
    assert!(st.message.contains("stashed"), "{}", st.message);
    assert_eq!(
        runner.dispatches(),
        vec![
            stash_move.clone(),
            toggle_special_expr(),
            focus_addr_expr(DECK),
        ]
    );
    assert_eq!(runner.remaining(), 0);

    // Special workspace was closed: move and focus BuffDeck, no toggle.
    let runner = FakeRunner::ok(vec![beside.clone(), monitors(false), stashed.clone()]);
    let st = stash_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Stashed);
    assert_eq!(runner.dispatches(), vec![stash_move, focus_addr_expr(DECK)]);
    assert_eq!(runner.remaining(), 0);

    // Already stashed and visible: only close it.
    let runner = FakeRunner::ok(vec![stashed.clone(), monitors(true), stashed]);
    let st = stash_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Stashed);
    assert_eq!(runner.dispatches(), vec![toggle_special_expr()]);
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn stash_when_closed_or_no_deck_does_nothing() {
    let c = cfg();
    let runner = FakeRunner::ok(vec![clients(vec![deck_win("1", 12.0, 1345.0)])]);
    let st = stash_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Closed);
    assert!(st.message.contains("not running"), "{}", st.message);
    assert!(runner.dispatches().is_empty());
    assert_eq!(runner.remaining(), 0);

    let runner = FakeRunner::ok(vec![clients(vec![desktop_win("9", 0.0, 800.0, true)])]);
    let st = stash_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::NoDeck);
    assert!(
        st.message.contains("BuffDeck window not found"),
        "{}",
        st.message
    );
    assert!(runner.dispatches().is_empty());
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn toggle_from_beside_stashes_and_from_stashed_shows() {
    let c = cfg();
    let beside = clients(vec![
        deck_win("1", 12.0, 1240.0),
        desktop_win("1", 1252.0, 760.0, false),
    ]);
    let stashed = clients(vec![
        deck_win("1", 12.0, 1240.0),
        desktop_win(STASH_WORKSPACE, 0.0, 800.0, false),
    ]);

    // Beside -> stash: status, stash read, monitors, final read.
    let runner = FakeRunner::ok(vec![
        beside.clone(),
        beside.clone(),
        monitors(false),
        stashed.clone(),
    ]);
    let st = toggle_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Stashed);
    assert_eq!(
        runner.dispatches(),
        vec![
            move_workspace_expr(DESK, STASH_WORKSPACE),
            focus_addr_expr(DECK),
        ]
    );
    assert_eq!(runner.remaining(), 0);

    // Stashed -> show: status, show initial, after move, final.
    let runner = FakeRunner::ok(vec![
        stashed.clone(),
        stashed,
        clients(vec![
            deck_win("1", 12.0, 1000.0),
            desktop_win("1", 1012.0, 1000.0, false),
        ]),
        beside,
    ]);
    let st = toggle_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::Beside);
    assert_eq!(runner.remaining(), 0);
    let d = runner.dispatches();
    assert_eq!(d[0], focus_addr_expr(DECK));
    assert_eq!(d[1], move_workspace_expr(DESK, "1"));
    assert_eq!(d[d.len() - 1], focus_addr_expr(DECK));
}

#[test]
fn failed_dispatch_reports_fresh_state_with_error_message() {
    struct FailingRunner {
        queries: RefCell<VecDeque<String>>,
    }
    impl Runner for FailingRunner {
        fn query(&self, _args: &[&str]) -> Result<String, String> {
            Ok(self
                .queries
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| "[]".into()))
        }
        fn dispatch(&self, expr: &str) -> Result<(), String> {
            Err(format!("Hyprland rejected the command: {expr}"))
        }
        fn launch(&self, _app: &Path) -> Result<(), String> {
            Ok(())
        }
        fn sleep_ms(&self, _ms: u64) {}
    }
    let c = cfg();
    let separate = clients(vec![
        deck_win("1", 12.0, 1345.0),
        desktop_win("9", 0.0, 800.0, true),
    ]);
    let r = FailingRunner {
        queries: RefCell::new(vec![separate.clone(), separate].into()),
    };
    let st = finish(&c, &r, show_with(&r, &c));
    assert_eq!(st.state, PaneState::Separate);
    assert!(
        st.message.contains("Hyprland rejected the command"),
        "{}",
        st.message
    );
}

#[test]
fn status_reports_unavailable_and_no_deck_without_dispatch() {
    let c = cfg();
    let runner = FakeRunner::new(vec![Err(
        "could not run hyprctl: No such file or directory".into(),
    )]);
    let st = query_status(&runner, &c);
    assert_eq!(st.state, PaneState::Unavailable);
    assert!(st.message.contains("not reachable"), "{}", st.message);
    assert!(!st.desktop_running);
    assert_eq!(runner.remaining(), 0);

    let runner = FakeRunner::ok(vec![clients(vec![desktop_win("9", 0.0, 800.0, true)])]);
    let st = toggle_with(&runner, &c).unwrap();
    assert_eq!(st.state, PaneState::NoDeck);
    assert!(
        st.message.contains("BuffDeck window not found"),
        "{}",
        st.message
    );
    assert!(runner.dispatches().is_empty());
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn json_has_stable_fields() {
    let c = cfg();
    let st = build_status(
        &c,
        &parse_clients(&clients(vec![
            deck_win("1", 12.0, 1240.0),
            desktop_win("1", 1252.0, 760.0, false),
        ]))
        .unwrap(),
    );
    let v = st.to_json();
    assert_eq!(v["schema"], 1);
    assert_eq!(v["state"], "beside");
    assert_eq!(v["desktop_running"], true);
    assert_eq!(v["desktop_on_deck_workspace"], true);
    assert_eq!(v["deck_workspace"], "1");
    assert_eq!(v["desktop_workspace"], "1");
    assert_eq!(v["deck_addr"], DECK);
    assert_eq!(v["desktop_addr"], DESK);
    assert!((v["ratio"].as_f64().unwrap() - DEFAULT_RATIO).abs() < 1e-9);
    assert!((v["deck_share_pct"].as_f64().unwrap() - 62.0).abs() < 0.01);
    assert_eq!(v["floating"], false);
    assert!(v["message"].as_str().unwrap().contains("62% / 38%"));
    assert!(st.to_json_string().starts_with('{'));

    let un = unavailable_status(&c, "down".into()).to_json();
    assert_eq!(un["state"], "unavailable");
    assert_eq!(un["desktop_running"], false);
    assert!(un["deck_workspace"].is_null());
    assert!(un["desktop_addr"].is_null());
    assert_eq!(un["message"], "down");
}

#[test]
fn describe_and_cli_usage() {
    let c = cfg();
    let st = build_status(
        &c,
        &parse_clients(&clients(vec![deck_win("1", 12.0, 1345.0)])).unwrap(),
    );
    assert!(st.describe().starts_with("closed: "), "{}", st.describe());
    assert_eq!(cli(&["bogus".to_string()]), 2);
    assert_eq!(cli(&["status".to_string(), "--nope".to_string()]), 2);
    assert_eq!(cli(&["status".to_string(), "extra".to_string()]), 2);
    assert_eq!(cli(&["--help".to_string()]), 0);
    assert_eq!(cli(&["desk".to_string(), "--cwd".to_string()]), 2);
    assert_eq!(cli(&["desk".to_string(), "--cwd=".to_string()]), 2);
}

#[test]
fn desk_opens_one_desktop_and_terminal() {
    let mut c = cfg();
    c.app = temp_app("desk-one");
    let work = std::env::temp_dir();
    let closed = clients(vec![deck_win("1", 12.0, 1868.0)]);
    let after_launch = clients(vec![
        deck_win("1", 12.0, 1868.0),
        desktop_win("9", 93.0, 800.0, true),
    ]);
    let with_term = clients(vec![
        deck_win("1", 12.0, 1868.0),
        desktop_win("9", 93.0, 800.0, true),
        pw(
            DESK_TERM_CLASS,
            "1",
            (1200.0, 500.0, 652.0, 520.0),
            false,
            TERM,
        ),
    ]);
    let arranged = clients(vec![
        pw(DECK_CLASS, "1", (12.0, 12.0, 1160.0, 1032.0), false, DECK),
        pw(
            DESKTOP_CLASS,
            "1",
            (1184.0, 12.0, 652.0, 510.0),
            false,
            DESK,
        ),
        pw(
            DESK_TERM_CLASS,
            "1",
            (1184.0, 534.0, 652.0, 510.0),
            false,
            TERM,
        ),
    ]);
    let runner = FakeRunner::ok(vec![closed, after_launch, with_term, arranged]);
    let st = desk_with(&runner, &c, Some(&work)).unwrap();
    assert_eq!(st.state, PaneState::Beside);
    assert_eq!(runner.launches.borrow().as_slice(), &[c.app.clone()]);
    assert_eq!(
        runner.terminals.borrow().as_slice(),
        &[("foot".to_string(), work)]
    );
    assert_eq!(
        runner.dispatches(),
        vec![
            focus_addr_expr(DECK),
            move_workspace_expr(DESK, "1"),
            float_disable_expr(DESK),
            focus_addr_expr(DESK),
            focus_addr_expr(DECK),
            layout_expr(desk_root_ratio()),
            focus_addr_expr(DESK),
            layout_expr(splitratio_value(true, 0.5)),
            focus_addr_expr(DECK),
        ]
    );
    assert!(st.message.contains("64%"), "{}", st.message);
    assert!(st.message.contains("right column 36%"), "{}", st.message);
    assert!(
        st.message
            .contains("Freebuff Desktop (top), terminal (bottom)"),
        "{}",
        st.message
    );
    assert!(!st.message.contains("partial"), "{}", st.message);
    assert!(!st.message.contains("did not open"), "{}", st.message);
    assert_eq!(runner.remaining(), 0);
    let _ = std::fs::remove_file(&c.app);
}

#[test]
fn desk_two_desktops_with_existing_terminal() {
    let c = cfg();
    let initial = clients(vec![
        deck_win("1", 12.0, 1868.0),
        desktop_win("9", 93.0, 800.0, false),
        pw(DESKTOP_CLASS, "9", (93.0, 0.0, 800.0, 1000.0), true, DESK2),
        pw(
            DESK_TERM_CLASS,
            "9",
            (100.0, 100.0, 652.0, 520.0),
            false,
            TERM,
        ),
    ]);
    let arranged = clients(vec![
        pw(DECK_CLASS, "1", (12.0, 12.0, 1160.0, 1032.0), false, DECK),
        pw(
            DESKTOP_CLASS,
            "1",
            (1184.0, 12.0, 652.0, 344.0),
            false,
            DESK,
        ),
        pw(
            DESK_TERM_CLASS,
            "1",
            (1184.0, 360.0, 652.0, 344.0),
            false,
            TERM,
        ),
        pw(
            DESKTOP_CLASS,
            "1",
            (1184.0, 708.0, 652.0, 344.0),
            false,
            DESK2,
        ),
    ]);
    let runner = FakeRunner::ok(vec![initial, arranged]);
    let st = desk_with(&runner, &c, None).unwrap();
    assert_eq!(st.state, PaneState::Beside);
    assert!(runner.launches.borrow().is_empty());
    assert!(runner.terminals.borrow().is_empty());
    assert_eq!(
        runner.dispatches(),
        vec![
            focus_addr_expr(DECK),
            move_workspace_expr(DESK, "1"),
            focus_addr_expr(DESK),
            move_workspace_expr(TERM, "1"),
            focus_addr_expr(DECK),
            layout_expr(desk_root_ratio()),
            focus_addr_expr(DESK),
            layout_expr(splitratio_value(true, 1.0 / 3.0)),
            focus_addr_expr(TERM),
            move_workspace_expr(DESK2, "1"),
            float_disable_expr(DESK2),
            focus_addr_expr(TERM),
            layout_expr(splitratio_value(true, 0.5)),
            focus_addr_expr(DECK),
        ]
    );
    assert!(
        st.message
            .contains("Freebuff Desktop 1 (top), terminal, Freebuff Desktop 2 (bottom)"),
        "{}",
        st.message
    );
    assert!(!st.message.contains("partial"), "{}", st.message);
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn desk_terminal_timeout_arranges_desktop_only() {
    let mut c = cfg();
    c.poll_ms = 4000;
    let step = clients(vec![
        deck_win("1", 12.0, 1868.0),
        desktop_win("9", 93.0, 800.0, false),
    ]);
    let arranged = clients(vec![
        pw(DECK_CLASS, "1", (12.0, 12.0, 1160.0, 1032.0), false, DECK),
        pw(
            DESKTOP_CLASS,
            "1",
            (1184.0, 12.0, 652.0, 1032.0),
            false,
            DESK,
        ),
    ]);
    let runner = FakeRunner::ok(vec![step.clone(), step.clone(), step, arranged]);
    let st = desk_with(&runner, &c, None).unwrap();
    assert_eq!(st.state, PaneState::Beside);
    assert!(
        st.message.contains("Desk terminal did not open"),
        "{}",
        st.message
    );
    assert_eq!(
        runner.terminals.borrow().as_slice(),
        &[("foot".to_string(), home_dir())]
    );
    assert_eq!(
        runner.dispatches(),
        vec![
            focus_addr_expr(DECK),
            move_workspace_expr(DESK, "1"),
            focus_addr_expr(DESK),
            focus_addr_expr(DECK),
            layout_expr(desk_root_ratio()),
            focus_addr_expr(DECK),
        ]
    );
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn desk_no_deck_or_hyprland_explains() {
    let c = cfg();
    let runner = FakeRunner::ok(vec![clients(vec![desktop_win("1", 0.0, 800.0, false)])]);
    let st = desk_with(&runner, &c, None).unwrap();
    assert_eq!(st.state, PaneState::NoDeck);
    assert!(
        st.message.contains("BuffDeck window not found"),
        "{}",
        st.message
    );
    assert!(runner.dispatches().is_empty());
    assert!(runner.launches.borrow().is_empty());
    assert_eq!(runner.remaining(), 0);

    let runner = FakeRunner::new(vec![Err("could not run hyprctl".into())]);
    let st = desk_with(&runner, &c, None).unwrap();
    assert_eq!(st.state, PaneState::Unavailable);
    assert!(
        st.message.contains("desk layout needs Hyprland"),
        "{}",
        st.message
    );
    assert!(runner.dispatches().is_empty());
    assert!(runner.launches.borrow().is_empty());
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn desk_keeps_other_tiles_and_reports_them() {
    let c = cfg();
    let initial = clients(vec![
        deck_win("1", 12.0, 1868.0),
        pw("foot", "1", (0.0, 0.0, 200.0, 1000.0), false, FOOT),
        desktop_win("9", 93.0, 800.0, false),
        pw(
            DESK_TERM_CLASS,
            "1",
            (1200.0, 500.0, 652.0, 520.0),
            false,
            TERM,
        ),
    ]);
    let arranged = clients(vec![
        pw(DECK_CLASS, "1", (12.0, 12.0, 1160.0, 1032.0), false, DECK),
        pw(
            DESKTOP_CLASS,
            "1",
            (1184.0, 12.0, 652.0, 510.0),
            false,
            DESK,
        ),
        pw(
            DESK_TERM_CLASS,
            "1",
            (1184.0, 534.0, 652.0, 510.0),
            false,
            TERM,
        ),
        pw("foot", "1", (1840.0, 12.0, 60.0, 1032.0), false, FOOT),
    ]);
    let runner = FakeRunner::ok(vec![initial, arranged]);
    let st = desk_with(&runner, &c, None).unwrap();
    assert_eq!(st.state, PaneState::Beside);
    assert!(
        st.message
            .contains("1 other tiled window on this workspace stays untouched"),
        "{}",
        st.message
    );
    assert!(!st.message.contains("partial"), "{}", st.message);
    assert!(runner.terminals.borrow().is_empty());
    assert_eq!(runner.remaining(), 0);
}

#[test]
fn desk_ratio_and_geometry_helpers() {
    assert!((desk_root_ratio() - 1.28).abs() < 1e-9);
    assert!((splitratio_value(true, 1.0 / 3.0) - 0.6667).abs() < 1e-3);
    assert!((splitratio_value(true, 0.5) - 1.0).abs() < 1e-9);
    let deck = Win {
        address: DECK.into(),
        class: DECK_CLASS.into(),
        workspace: "1".into(),
        x: 12.0,
        y: 12.0,
        w: 1160.0,
        h: 1032.0,
        floating: false,
    };
    let d1 = Win {
        address: DESK.into(),
        class: DESKTOP_CLASS.into(),
        workspace: "1".into(),
        x: 1184.0,
        y: 12.0,
        w: 652.0,
        h: 510.0,
        floating: false,
    };
    let tm = Win {
        address: TERM.into(),
        class: DESK_TERM_CLASS.into(),
        workspace: "1".into(),
        x: 1184.0,
        y: 534.0,
        w: 652.0,
        h: 510.0,
        floating: false,
    };
    let good = desk_geometry(
        &[deck.clone(), d1.clone(), tm.clone()],
        DECK,
        &[DESK.into()],
        Some(TERM),
        "1",
    );
    assert!(good.ok, "{:?}", good.issue);
    assert!((63.0..65.0).contains(&good.share_pct.unwrap()));
    assert_eq!(good.others, 0);

    let mut side = tm.clone();
    side.x = 1840.0;
    let bad = desk_geometry(
        &[deck.clone(), d1.clone(), side],
        DECK,
        &[DESK.into()],
        Some(TERM),
        "1",
    );
    assert!(!bad.ok);
    assert!(
        bad.issue.as_deref().unwrap().contains("column"),
        "{:?}",
        bad.issue
    );

    let mut top = tm.clone();
    top.y = 0.0;
    let bad_order = desk_geometry(
        &[deck.clone(), d1.clone(), top],
        DECK,
        &[DESK.into()],
        Some(TERM),
        "1",
    );
    assert!(!bad_order.ok);
    assert!(
        bad_order.issue.as_deref().unwrap().contains("below"),
        "{:?}",
        bad_order.issue
    );

    let mut floating = d1.clone();
    floating.floating = true;
    let bad_float = desk_geometry(
        &[deck.clone(), floating, tm.clone()],
        DECK,
        &[DESK.into()],
        Some(TERM),
        "1",
    );
    assert!(!bad_float.ok);
    assert!(
        bad_float.issue.as_deref().unwrap().contains("floating"),
        "{:?}",
        bad_float.issue
    );

    let foot = Win {
        address: FOOT.into(),
        class: "foot".into(),
        workspace: "1".into(),
        x: 1840.0,
        y: 12.0,
        w: 40.0,
        h: 1032.0,
        floating: false,
    };
    let with_foot = desk_geometry(&[deck, d1, tm, foot], DECK, &[DESK.into()], Some(TERM), "1");
    assert!(with_foot.ok, "{:?}", with_foot.issue);
    assert_eq!(with_foot.others, 1);
}
