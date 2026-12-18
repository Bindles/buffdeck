//! Reliable sign-in helpers for the Freebuff CLI inside a Deck tab.
//!
//! The CLI shows a login screen ("Press ENTER to login"), opens a browser link
//! and later writes `credentials.json`. BuffDeck makes the step automatic:
//!
//! - [`login_info`] reads every login stage from the terminal snapshot: the
//!   initial Enter prompt, the wrapped URL that follows, the "Waiting for
//!   login..." screen, and timeout/error screens.
//! - [`login_url`] rebuilds the full browser link even when the TUI wraps it
//!   across several terminal rows.
//! - [`LoginAuto`] is a small per-tab state machine: press Enter (with fast
//!   retries), open the link once, press Enter once more after sign-in. After
//!   the retry cap it emits one [`LoginEvent::Stuck`] notice and then keeps
//!   retrying slowly; the app can switch to the plain `freebuff login`
//!   fallback and the UI always shows OPEN LINK / COPY LINK buttons.
//! - [`spawn_open_url`] tries a chain of browser openers (`xdg-open`, `gio
//!   open`, `$BROWSER`, sensible-browser, common browsers) until one starts.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Delay between automatic Enter presses while the login prompt stays up.
pub const RETRY_MS: i64 = 1_300;
/// Maximum fast automatic Enter presses for one login screen.
pub const MAX_ATTEMPTS: u32 = 5;
/// Delay between slow retries after the fast retry cap (and the Stuck notice).
pub const SLOW_RETRY_MS: i64 = 5_200;

/// One thing the app should do after [`LoginAuto::tick`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginEvent {
    /// Send `\r` to the tab's terminal.
    PressEnter,
    /// Open this http(s) link in the browser (once per distinct URL).
    OpenUrl(String),
    /// The account became signed in (rising edge of `logged_in`).
    SignedIn,
    /// The retry cap passed and the login prompt is still up (one notice).
    Stuck,
}

/// What the terminal currently shows for sign-in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoginInfo {
    /// Any login stage is on screen (prompt, link, waiting, error, plain login).
    pub on_login: bool,
    /// The CLI asks for Enter before it creates a login link.
    pub needs_enter: bool,
    /// The CLI shows the login link and waits for the browser sign-in.
    pub waiting: bool,
    /// The CLI reports a login timeout/error; a fresh login is needed.
    pub error: bool,
    /// Full http(s) login link found on the screen, unwrapped.
    pub url: Option<String>,
}

/// True when the terminal text shows the initial CLI login prompt. The main
/// phrase is "Press ENTER to login" (also "log in" / "sign in"); "press enter
/// to continue" only counts when login words are on the same screen.
pub fn login_prompt(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let compact = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    const DIRECT: [&str; 5] = [
        "press enter to login",
        "press enter to log in",
        "press enter to log-in",
        "press enter to sign in",
        "press enter to sign-in",
    ];
    if DIRECT.iter().any(|p| compact.contains(p)) {
        return true;
    }
    let has_enter = compact.contains("press enter to continue");
    let login_words = lower.contains("login")
        || lower.contains("log in")
        || lower.contains("log-in")
        || lower.contains("sign in")
        || lower.contains("sign-in")
        || lower.contains("signed in")
        || lower.contains("logged in");
    has_enter && login_words
}

/// True for a usable http(s) URL with a non-empty host.
pub fn is_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && host.chars().any(|c| c.is_ascii_alphanumeric())
}

/// True when a trimmed wrapped row can be the next piece of a URL printed on
/// the previous row. The CLI breaks wrapped links at `/`, `?`, `&` or `=`;
/// plain `freebuff login` lets the terminal hard-wrap anywhere. UI rows such
/// as `[ Copy link (c) ]` or `Waiting for login...` contain spaces and stop
/// the join.
fn is_url_continuation(segment: &str) -> bool {
    let mut chars = segment.chars();
    match chars.next() {
        Some(c) if c.is_ascii_graphic() => {}
        _ => return false,
    }
    segment.chars().all(|c| {
        c.is_ascii_graphic()
            && !matches!(
                c,
                '"' | '<' | '>' | '`' | '|' | '\\' | '^' | '{' | '}' | '[' | ']' | '(' | ')'
            )
    })
}

/// First http(s) URL in the terminal text, joining rows wrapped by the TUI or
/// plain terminal so the auth code arrives complete. Trailing punctuation
/// from prose, such as `.` or `)`, is removed.
pub fn login_url(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let mut best: Option<usize> = None;
    for scheme in ["https://", "http://"] {
        if let Some(pos) = lower.find(scheme)
            && best.is_none_or(|b| pos < b)
        {
            best = Some(pos);
        }
    }
    let start = best?;
    let rest = &text[start..];
    let mut url = String::new();
    for (idx, raw_line) in rest.split('\n').enumerate() {
        let line = raw_line.trim_end_matches('\r');
        let segment = if idx == 0 {
            line
        } else {
            let t = line.trim();
            if t.is_empty() || !is_url_continuation(t) {
                break;
            }
            t
        };
        let end = segment
            .char_indices()
            .find(|(_, c)| {
                c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '`' | '|')
            })
            .map(|(i, _)| i)
            .unwrap_or(segment.len());
        let piece = &segment[..end];
        if piece.is_empty() {
            break;
        }
        url.push_str(piece);
        if end < segment.len() {
            break;
        }
    }
    let url = url.trim_end_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '\'' | '"'
        )
    });
    if is_http_url(url) {
        Some(url.to_string())
    } else {
        None
    }
}

/// Read the current login stage from a terminal snapshot.
pub fn login_info(text: &str) -> LoginInfo {
    let lower = text.to_ascii_lowercase();
    let compact = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    let needs_enter = login_prompt(text);
    let waiting = lower.contains("waiting for login");
    let url_banner = compact.contains("open this url in your browser to login")
        || compact.contains("open this url in your browser to log in")
        || compact.contains("open this url to login")
        || compact.contains("open this url to log in")
        || compact.contains("open this url to sign in");
    let copy_hint =
        compact.contains("copy link (c)") || compact.contains("press c to copy the full link");
    let first_line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_ascii_lowercase();
    let plain_banner = first_line == "freebuff login"
        || first_line == "codebuff login"
        || lower.contains("generating login url")
        || lower.contains("please open the url above manually");
    let login_words = lower.contains("login")
        || lower.contains("log in")
        || lower.contains("log-in")
        || lower.contains("sign in")
        || lower.contains("sign-in")
        || lower.contains("signed in")
        || lower.contains("logged in");
    let error = lower.contains("login timed out")
        || lower.contains("failed to generate login url")
        || lower.contains("login was aborted")
        || (lower.contains("error:")
            && login_words
            && (lower.contains("try again") || lower.contains("restart the cli")))
        || (lower.contains("api key")
            && lower.contains("invalid")
            && (lower.contains("log in again") || lower.contains("login again")));
    let on_login = needs_enter
        || waiting
        || url_banner
        || copy_hint
        || plain_banner
        || error
        || (compact.contains("press enter to continue") && login_words);
    let url = if on_login { login_url(text) } else { None };
    LoginInfo {
        on_login,
        needs_enter,
        waiting: waiting || url_banner || copy_hint || (on_login && url.is_some()),
        error,
        url,
    }
}

/// Per-tab login automation state. Call [`LoginAuto::tick`] on every app tick
/// while a CLI session is alive; it returns only actions that are due.
#[derive(Clone, Debug, Default)]
pub struct LoginAuto {
    /// Last known signed-in state. A rising edge emits [`LoginEvent::SignedIn`]
    /// once; tabs started for an already signed-in account begin at `true`.
    baseline_logged_in: bool,
    /// True while the tab shows any login screen stage.
    on_screen: bool,
    /// Automatic Enter presses sent for this login screen.
    attempts: u32,
    /// Earliest time for the next Enter (or the stuck notice).
    next_attempt_at: i64,
    /// Login URL already opened for this login screen.
    current_url: Option<String>,
    /// The stuck notice was emitted for this login screen.
    stuck_sent: bool,
    /// The final Enter after `logged_in` turned true was emitted.
    final_enter_sent: bool,
}

impl LoginAuto {
    /// Fresh state for a tab, seeded with the account's signed-in state.
    pub fn new(logged_in: bool) -> Self {
        Self {
            baseline_logged_in: logged_in,
            ..Self::default()
        }
    }

    /// True while a login screen is active (so profile polling can run faster).
    pub fn is_active(&self) -> bool {
        self.on_screen
    }

    /// Advance the state machine. Pure: all timing comes from `now_ms`.
    ///
    /// `login_screen` is true for any login stage; `needs_enter` is true only
    /// while the CLI shows the "Press ENTER to login" prompt. After the fast
    /// retry cap the machine emits one `Stuck` notice, then retries slowly
    /// while the prompt stays up so a dropped early Enter never strands login.
    pub fn tick(
        &mut self,
        now_ms: i64,
        login_screen: bool,
        needs_enter: bool,
        logged_in: bool,
        url: Option<String>,
    ) -> Vec<LoginEvent> {
        let mut events = Vec::new();
        if !login_screen {
            // Login screen is gone: allow a new episode later and notice a
            // rising edge of `logged_in` (the CLI may clear the screen and
            // write credentials in the same moment).
            self.on_screen = false;
            self.attempts = 0;
            self.next_attempt_at = 0;
            self.current_url = None;
            self.stuck_sent = false;
            self.final_enter_sent = false;
            if logged_in {
                if !self.baseline_logged_in {
                    self.baseline_logged_in = true;
                    events.push(LoginEvent::SignedIn);
                }
            } else {
                self.baseline_logged_in = false;
            }
            return events;
        }

        if !self.on_screen {
            self.on_screen = true;
            self.attempts = 0;
            self.next_attempt_at = 0;
            self.current_url = None;
            self.stuck_sent = false;
            self.final_enter_sent = false;
        }

        if let Some(raw) = url.as_deref() {
            let u = raw.trim();
            if is_http_url(u) && self.current_url.as_deref() != Some(u) {
                self.current_url = Some(u.to_string());
                events.push(LoginEvent::OpenUrl(u.to_string()));
            }
        }

        if logged_in && !self.baseline_logged_in {
            self.baseline_logged_in = true;
            if !self.final_enter_sent {
                self.final_enter_sent = true;
                events.push(LoginEvent::PressEnter);
                events.push(LoginEvent::SignedIn);
            }
            return events;
        }

        // After the final Enter, wait for the login screen to clear.
        if self.final_enter_sent {
            return events;
        }

        if needs_enter {
            if self.attempts < MAX_ATTEMPTS {
                if now_ms >= self.next_attempt_at {
                    self.attempts += 1;
                    self.next_attempt_at = now_ms.saturating_add(RETRY_MS);
                    events.push(LoginEvent::PressEnter);
                }
            } else if !self.stuck_sent {
                if now_ms >= self.next_attempt_at {
                    self.stuck_sent = true;
                    self.next_attempt_at = now_ms.saturating_add(SLOW_RETRY_MS);
                    events.push(LoginEvent::Stuck);
                }
            } else if now_ms >= self.next_attempt_at {
                self.next_attempt_at = now_ms.saturating_add(SLOW_RETRY_MS);
                events.push(LoginEvent::PressEnter);
            }
        }
        events
    }
}

/// Browser opener commands for a login URL, in fallback order. With a custom
/// binary (`BUFFDECK_OPEN_URL_BIN`) only that binary is used. Otherwise:
/// `xdg-open`, `gio open`, `$BROWSER`, `sensible-browser`, `x-www-browser`,
/// then common desktop browsers.
pub fn open_url_candidates(url: &str, custom_bin: Option<&str>) -> Vec<(String, Vec<String>)> {
    if let Some(bin) = custom_bin.map(str::trim).filter(|b| !b.is_empty()) {
        return vec![(bin.to_string(), vec![url.to_string()])];
    }
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut push = |bin: String, args: Vec<String>| {
        if bin.is_empty() || seen.iter().any(|s| s == &bin) {
            return;
        }
        seen.push(bin.clone());
        out.push((bin, args));
    };
    #[cfg(windows)]
    {
        // `start` returns at once and hands the URL to the default browser.
        // The empty title argument is required so a quoted URL is not taken as a title.
        push(
            "cmd".into(),
            vec!["/C".into(), "start".into(), "".into(), url.to_string()],
        );
        push(
            "rundll32".into(),
            vec!["url.dll,FileProtocolHandler".into(), url.to_string()],
        );
    }
    #[cfg(not(windows))]
    {
        push("xdg-open".into(), vec![url.to_string()]);
        push("gio".into(), vec!["open".into(), url.to_string()]);
        if let Ok(browser) = std::env::var("BROWSER") {
            for entry in browser.split(':') {
                let mut parts = entry.split_whitespace();
                if let Some(bin) = parts.next() {
                    let mut args: Vec<String> = parts.map(str::to_string).collect();
                    args.push(url.to_string());
                    push(bin.to_string(), args);
                }
            }
        }
        for bin in [
            "sensible-browser",
            "x-www-browser",
            "google-chrome",
            "chromium",
            "chromium-browser",
            "firefox",
            "brave-browser",
            "microsoft-edge",
            "vivaldi",
            "opera",
        ] {
            push(bin.into(), vec![url.to_string()]);
        }
    }
    out
}

/// Command line used to open a login URL: `BUFFDECK_OPEN_URL_BIN <url>` when
/// set (tests use a fake recorder), else `xdg-open <url>`.
#[cfg(test)]
pub fn open_url_spec(url: &str, custom_bin: Option<&str>) -> (String, Vec<String>) {
    open_url_candidates(url, custom_bin)
        .into_iter()
        .next()
        .unwrap_or_else(|| ("xdg-open".to_string(), vec![url.to_string()]))
}

/// Try one opener. Returns true when it exits successfully, or stays running
/// after a short grace period (some browsers block until the window closes).
/// A missing binary or a quick non-zero exit lets the next opener run.
fn try_open_candidate(bin: &str, args: &[String]) -> bool {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_millis(1_200);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                    return true;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => return false,
        }
    }
}

/// Open an http(s) login link without blocking the UI thread. Returns true
/// when at least one opener candidate is queued; the chain runs on a worker
/// thread and skips openers that are missing or fail. The sign-in bar always
/// shows OPEN LINK / COPY LINK so sign-in does not depend on the browser
/// opener working.
pub fn spawn_open_url(url: &str) -> bool {
    if !is_http_url(url) {
        return false;
    }
    let custom = std::env::var("BUFFDECK_OPEN_URL_BIN").ok();
    let candidates = open_url_candidates(url, custom.as_deref());
    if candidates.is_empty() {
        return false;
    }
    std::thread::spawn(move || {
        for (bin, args) in candidates {
            if try_open_candidate(&bin, &args) {
                return;
            }
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_prompt_matches_variants_but_not_normal_text() {
        assert!(login_prompt("Press ENTER to login"));
        assert!(login_prompt("  Press   ENTER to log in  "));
        assert!(login_prompt("Press Enter to sign in"));
        assert!(login_prompt("Login successful.\nPress ENTER to continue"));
        assert!(!login_prompt("Ready. Type a prompt and press Enter."));
        assert!(!login_prompt("Press ENTER to continue"));
        assert!(!login_prompt("Press ENTER to send the prompt"));
        assert!(!login_prompt("normal chat answer with no prompt"));
    }

    #[test]
    fn login_info_sees_every_tui_stage() {
        let prompt = login_info("Freebuff login required\nPress ENTER to login...");
        assert!(prompt.on_login && prompt.needs_enter && !prompt.waiting && !prompt.error);
        assert_eq!(prompt.url, None);

        let waiting = login_info(
            "Open this URL in your browser to login:\nhttps://example.test/login?code=abc\n[ Copy link (c) ]\nWaiting for login...",
        );
        assert!(waiting.on_login && waiting.waiting && !waiting.needs_enter);
        assert_eq!(
            waiting.url.as_deref(),
            Some("https://example.test/login?code=abc")
        );

        let plain = login_info(
            "\nFreebuff Login\n\nGenerating login URL...\n\nOpen this URL in your browser to log in:\n\nhttps://example.test/plain?x=1\n\nWaiting for login...",
        );
        assert!(plain.on_login && !plain.needs_enter);
        assert_eq!(plain.url.as_deref(), Some("https://example.test/plain?x=1"));

        let failed = login_info("Error: Login timed out. Please try again.\nPress ENTER to login");
        assert!(failed.on_login && failed.error);

        let normal =
            login_info("Ready. Type a prompt and press Enter. See https://example.test/docs");
        assert!(!normal.on_login);
        assert_eq!(normal.url, None);
    }

    #[test]
    fn login_url_finds_first_http_link_and_unwraps_wrapped_rows() {
        assert_eq!(
            login_url("Press ENTER to login\nOpen: https://example.test/login?code=abc."),
            Some("https://example.test/login?code=abc".to_string())
        );
        assert_eq!(
            login_url("see (http://localhost:3000/auth), then wait"),
            Some("http://localhost:3000/auth".to_string())
        );
        assert_eq!(login_url("no link here"), None);
        assert_eq!(
            login_url("file:///tmp/x https://ok.test/"),
            Some("https://ok.test/".to_string())
        );
        // TUI formatUrl breaks at '/', '?', '&', '='; rows must be joined.
        let wrapped = "Freebuff login required\nPress ENTER to login...\nOpen this URL in your browser to login:\nhttps://example.test/login/\nverify?flow=wrapped&\nstate=abc123\n⚠ The link wraps across lines — clicking it will cut it off. Press c to copy the full link instead.\n[ Copy link (c) ]\nWaiting for login...";
        assert_eq!(
            login_url(wrapped),
            Some("https://example.test/login/verify?flow=wrapped&state=abc123".to_string())
        );
        // Plain terminal hard wrap with no logical break also re-joins.
        let hard = "open https://example.test/very/long/pa\nth?code=xyz\n\nWaiting for login...";
        assert_eq!(
            login_url(hard),
            Some("https://example.test/very/long/path?code=xyz".to_string())
        );
        // A sentence after the link has spaces and must not be appended.
        let prose = "Open https://example.test/login\nWaiting for login...";
        assert_eq!(
            login_url(prose),
            Some("https://example.test/login".to_string())
        );
        assert!(!is_http_url("https://"));
        assert!(!is_http_url("ftp://example.test"));
    }

    #[test]
    fn auto_presses_enter_retries_then_reports_stuck_and_keeps_slow_retry() {
        let mut a = LoginAuto::new(false);
        // First tick on the login prompt presses Enter at once.
        assert_eq!(
            a.tick(1_000, true, true, false, None),
            vec![LoginEvent::PressEnter]
        );
        // No press again before the retry delay.
        assert!(a.tick(1_500, true, true, false, None).is_empty());
        let mut presses = 1;
        let mut t = 1_000;
        while presses < MAX_ATTEMPTS {
            t += RETRY_MS;
            let ev = a.tick(t, true, true, false, None);
            assert_eq!(ev, vec![LoginEvent::PressEnter]);
            presses += 1;
        }
        // Cap reached: one Stuck notice after the delay.
        assert!(a.tick(t + RETRY_MS - 1, true, true, false, None).is_empty());
        assert_eq!(
            a.tick(t + RETRY_MS, true, true, false, None),
            vec![LoginEvent::Stuck]
        );
        assert!(
            a.tick(t + RETRY_MS + SLOW_RETRY_MS - 1, true, true, false, None)
                .is_empty()
        );
        // Slow retries keep going so a late-arriving CLI can still sign in.
        let t2 = t + RETRY_MS + SLOW_RETRY_MS;
        assert_eq!(
            a.tick(t2, true, true, false, None),
            vec![LoginEvent::PressEnter]
        );
        assert!(a.tick(t2 + 100, true, true, false, None).is_empty());
        // No Stuck repeat on later slow cycles.
        assert_eq!(
            a.tick(t2 + SLOW_RETRY_MS, true, true, false, None),
            vec![LoginEvent::PressEnter]
        );
    }

    #[test]
    fn auto_does_not_press_enter_once_link_is_shown() {
        let mut a = LoginAuto::new(false);
        let url = Some("https://example.test/login?x=1".to_string());
        let ev = a.tick(0, true, false, false, url.clone());
        assert_eq!(
            ev,
            vec![LoginEvent::OpenUrl(
                "https://example.test/login?x=1".to_string()
            )]
        );
        for t in [RETRY_MS, 2 * RETRY_MS, 20 * RETRY_MS] {
            assert!(a.tick(t, true, false, false, url.clone()).is_empty());
        }
        assert!(a.is_active());
    }

    #[test]
    fn auto_opens_url_once_per_distinct_link() {
        let mut a = LoginAuto::new(false);
        let url = Some("https://example.test/login?x=1".to_string());
        let ev = a.tick(0, true, true, false, url.clone());
        assert_eq!(
            ev,
            vec![
                LoginEvent::OpenUrl("https://example.test/login?x=1".to_string()),
                LoginEvent::PressEnter
            ]
        );
        // Same URL on the next tick is not opened again.
        let ev = a.tick(RETRY_MS, true, true, false, url);
        assert_eq!(ev, vec![LoginEvent::PressEnter]);
        // A new URL opens once.
        let ev = a.tick(
            2 * RETRY_MS,
            true,
            true,
            false,
            Some("https://example.test/other".into()),
        );
        assert_eq!(
            ev,
            vec![
                LoginEvent::OpenUrl("https://example.test/other".to_string()),
                LoginEvent::PressEnter
            ]
        );
    }

    #[test]
    fn signed_in_sends_one_final_enter_and_notices_once() {
        let mut a = LoginAuto::new(false);
        assert_eq!(
            a.tick(0, true, true, false, None),
            vec![LoginEvent::PressEnter]
        );
        // Credentials detected while the login screen is still visible.
        let ev = a.tick(500, true, true, true, None);
        assert_eq!(ev, vec![LoginEvent::PressEnter, LoginEvent::SignedIn]);
        // No repeats on later ticks.
        assert!(a.tick(1_000, true, true, true, None).is_empty());
        assert!(a.tick(2_000, true, true, true, None).is_empty());
        // Screen clears: still signed in, no second notice.
        assert!(a.tick(3_000, false, false, true, None).is_empty());
    }

    #[test]
    fn signed_in_after_screen_clears_notices_once() {
        let mut a = LoginAuto::new(false);
        assert_eq!(
            a.tick(0, true, true, false, None),
            vec![LoginEvent::PressEnter]
        );
        // CLI clears the login screen and writes credentials together.
        assert!(a.tick(1_000, false, false, false, None).is_empty());
        assert_eq!(
            a.tick(1_200, false, false, true, None),
            vec![LoginEvent::SignedIn]
        );
        assert!(a.tick(1_400, false, false, true, None).is_empty());
        // A later login screen can auto-advance again.
        let ev = a.tick(2_000, true, true, true, None);
        assert_eq!(ev, vec![LoginEvent::PressEnter]);
    }

    #[test]
    fn already_signed_in_tab_starts_quiet() {
        let mut a = LoginAuto::new(true);
        assert!(a.tick(0, false, false, true, None).is_empty());
        // A login screen on an already signed-in account still gets Enter,
        // but no SignedIn notice.
        let ev = a.tick(100, true, true, true, None);
        assert_eq!(ev, vec![LoginEvent::PressEnter]);
        assert!(!ev.contains(&LoginEvent::SignedIn));
    }

    #[test]
    fn prompt_gone_resets_episode() {
        let mut a = LoginAuto::new(false);
        assert_eq!(
            a.tick(0, true, true, false, None),
            vec![LoginEvent::PressEnter]
        );
        assert!(a.tick(100, false, false, false, None).is_empty());
        assert!(!a.is_active());
        // A new login screen starts from the first attempt again.
        assert_eq!(
            a.tick(200, true, true, false, None),
            vec![LoginEvent::PressEnter]
        );
    }

    #[test]
    fn normal_screens_do_nothing() {
        let mut a = LoginAuto::new(false);
        for t in [0, 1_000, 5_000, 50_000] {
            assert!(
                a.tick(t, false, false, false, Some("https://ignored.test/".into()))
                    .is_empty()
            );
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn open_url_candidates_chain_and_custom_override() {
        let (bin, args) = open_url_spec("https://x.test/a", Some("/tmp/fake-open"));
        assert_eq!(bin, "/tmp/fake-open");
        assert_eq!(args, vec!["https://x.test/a".to_string()]);
        let (bin, args) = open_url_spec("https://x.test/a", None);
        assert_eq!(bin, "xdg-open");
        assert_eq!(args, vec!["https://x.test/a".to_string()]);
        let custom = open_url_candidates("https://x.test/a", Some("/tmp/fake-open"));
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0].0, "/tmp/fake-open");
        let chain = open_url_candidates("https://x.test/a", None);
        let bins: Vec<&str> = chain.iter().map(|(b, _)| b.as_str()).collect();
        assert_eq!(bins.first().copied(), Some("xdg-open"));
        assert!(bins.contains(&"gio"));
        assert!(bins.contains(&"sensible-browser"));
        assert!(bins.contains(&"firefox"));
        let gio = chain.iter().find(|(b, _)| b == "gio").unwrap();
        assert_eq!(
            gio.1,
            vec!["open".to_string(), "https://x.test/a".to_string()]
        );
        assert!(!spawn_open_url("file:///etc/passwd"));
    }

    #[cfg(windows)]
    #[test]
    fn open_url_candidates_windows_uses_cmd_start() {
        let (bin, args) = open_url_spec("https://x.test/a", None);
        assert_eq!(bin, "cmd");
        assert_eq!(
            args,
            vec![
                "/C".to_string(),
                "start".to_string(),
                "".to_string(),
                "https://x.test/a".to_string()
            ]
        );
        let custom = open_url_candidates("https://x.test/a", Some("C:/fake-open.exe"));
        assert_eq!(custom.len(), 1);
        assert_eq!(custom[0].0, "C:/fake-open.exe");
        assert!(!spawn_open_url(
            "file:///C:/Windows/System32/drivers/etc/hosts"
        ));
    }
}
