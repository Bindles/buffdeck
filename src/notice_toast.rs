//! Drawn notice toast: a dark rounded card stack in the bottom-right corner.
//!
//! The hidden BuffDeck app owns one borderless, no-focus, click-through window
//! in the same process. `AppView` keeps the single watcher for
//! `<live home>/notices.md` and its `notices.seen` cursor; it hands new lines
//! here. Up to 3 cards show at once, oldest at the top; a 4th waits for a
//! slot. A card fades and slides 10 px in, stays 12 s (13 s when the text is
//! long), then fades out over 400 ms. `reduce_motion` keeps a plain fade.
//! While `notify::desktop_quiet()` is true (fullscreen app/game or a quiet
//! desktop), the cards are held and shown in order when the screen is free.
//! No sound. Clicks pass through. The tray stays off.

use gpui_kit::*;
use std::collections::VecDeque;
use std::time::Duration;

use crate::notices::Notice;
use crate::theme::{hx, hxa};
use crate::widgets::FONT_UI;

/// Window class and title of the one drawn toast window.
#[cfg(windows)]
pub const WINDOW_CLASS: &str = "Zed::Window";
pub const WINDOW_TITLE: &str = "BuffDeck Notice Toast";

/// Card size in logical pixels: about 360 by 90.
pub const CARD_W: f32 = 360.0;
pub const CARD_H: f32 = 90.0;
/// Gap between stacked cards.
pub const CARD_GAP: f32 = 10.0;
/// Window padding: room for the soft shadow and 12 px off the screen edge.
pub const PAD_LEFT: f32 = 22.0;
pub const PAD_TOP: f32 = 22.0;
pub const PAD_RIGHT: f32 = 12.0;
pub const PAD_BOTTOM: f32 = 12.0;

pub const MAX_CARDS: usize = 3;
/// Short appear fade/slide.
pub const APPEAR_MS: i64 = 220;
/// Plain fade-out.
pub const FADE_MS: i64 = 400;
/// Normal read time and the longer time for long text.
pub const DWELL_MS: i64 = 12_000;
pub const DWELL_LONG_MS: i64 = 13_000;
/// Characters above this count get the longer dwell (about two lines).
pub const LONG_TEXT_CHARS: usize = 38;
/// Slide distance on appear.
pub const SLIDE_PX: f32 = 10.0;

const CARD_BG: u32 = 0x171C24;
const CARD_BORDER: u32 = 0x2C3644;
const TEXT_WHITE: u32 = 0xF7FAFF;
const PC_ASUS: u32 = 0x5EEAD4;
const PC_AW: u32 = 0xFFC857;
const PC_LEGION: u32 = 0xB49CFF;
const PC_OTHER: u32 = 0x76B5FF;

/// One card on screen. `age_ms` stops while the desktop is quiet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveCard {
    pub notice: Notice,
    pub age_ms: i64,
    pub dwell_ms: i64,
}

/// Pure card queue: stack order, the 3-card limit, the 4th waiting, and the
/// fullscreen hold. No window or timer here, so tests cover it directly.
#[derive(Debug, Default)]
pub struct ToastQueue {
    /// Oldest first: index 0 is the top card, the newest is at the bottom.
    pub active: Vec<ActiveCard>,
    /// New notices waiting for a free card slot or for fullscreen to end.
    pub pending: VecDeque<Notice>,
}

impl ToastQueue {
    pub fn push(&mut self, notices: impl IntoIterator<Item = Notice>) {
        self.pending.extend(notices);
    }

    /// Advance active cards, remove finished ones, then fill free slots in
    /// arrival order. Returns the notices that start showing now.
    /// When `quiet` is true, timers pause and nothing new shows.
    pub fn step(&mut self, dt_ms: i64, quiet: bool) -> Vec<Notice> {
        if quiet {
            return Vec::new();
        }
        let dt = dt_ms.max(0);
        for card in &mut self.active {
            card.age_ms = card.age_ms.saturating_add(dt);
        }
        self.active
            .retain(|card| card.age_ms < card.dwell_ms + FADE_MS);
        let mut shown = Vec::new();
        while self.active.len() < MAX_CARDS {
            let Some(notice) = self.pending.pop_front() else {
                break;
            };
            let dwell_ms = dwell_for(&notice.text);
            shown.push(notice.clone());
            self.active.push(ActiveCard {
                notice,
                age_ms: 0,
                dwell_ms,
            });
        }
        shown
    }

    pub fn has_work(&self) -> bool {
        !self.active.is_empty() || !self.pending.is_empty()
    }
}

/// Long text gets 13 seconds; short text gets 12 seconds.
pub fn dwell_for(text: &str) -> i64 {
    if text.chars().count() > LONG_TEXT_CHARS {
        DWELL_LONG_MS
    } else {
        DWELL_MS
    }
}

/// PC accent color for the small-caps name and the left bar.
pub fn pc_color(pc: &str) -> u32 {
    match crate::pc_status::canonical_pc(pc).as_str() {
        "asus" => PC_ASUS,
        "aw" => PC_AW,
        "legion" => PC_LEGION,
        _ => PC_OTHER,
    }
}

pub fn pc_title(pc: &str) -> String {
    crate::pc_status::display_label(pc).to_uppercase()
}

fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Card opacity and downward slide for an age. `reduce_motion` removes the
/// slide and keeps a plain linear fade in and out.
pub fn card_pose(age_ms: i64, dwell_ms: i64, reduce_motion: bool) -> (f32, f32) {
    let age = age_ms.max(0);
    let appear_t = (age as f32 / APPEAR_MS as f32).clamp(0.0, 1.0);
    let show_alpha = if reduce_motion {
        appear_t
    } else {
        ease_out_cubic(appear_t)
    };
    let fade_alpha = if age <= dwell_ms {
        1.0
    } else {
        (1.0 - (age - dwell_ms) as f32 / FADE_MS as f32).clamp(0.0, 1.0)
    };
    let alpha = (show_alpha * fade_alpha).clamp(0.0, 1.0);
    let slide = if reduce_motion {
        0.0
    } else {
        (1.0 - ease_out_cubic(appear_t)) * SLIDE_PX
    };
    (alpha, slide)
}

/// Window size in logical pixels for `cards` stacked cards.
pub fn window_size(cards: usize) -> (f32, f32) {
    let w = PAD_LEFT + CARD_W + PAD_RIGHT;
    let h = if cards == 0 {
        PAD_TOP + 1.0 + PAD_BOTTOM
    } else {
        PAD_TOP + cards as f32 * CARD_H + (cards.saturating_sub(1)) as f32 * CARD_GAP + PAD_BOTTOM
    };
    (w, h)
}

/// Top position of card `index` inside the toast window.
pub fn card_top(index: usize) -> f32 {
    PAD_TOP + index as f32 * (CARD_H + CARD_GAP)
}

/// The drawn toast view. Its own borderless window is the root view.
pub struct NoticeToastView {
    queue: ToastQueue,
    reduce_motion: bool,
    /// Native window handle as `isize`; 0 until attached/looked up.
    #[cfg(windows)]
    hwnd: isize,
    animating: bool,
    quiet: bool,
    /// A background `desktop_quiet()` check in flight. The process scan behind
    /// that check takes a few hundred ms, so it never runs on the UI thread
    /// while cards animate.
    quiet_rx: Option<std::sync::mpsc::Receiver<bool>>,
    last_quiet_check_ms: i64,
    last_tick_ms: i64,
    #[cfg(windows)]
    last_placed_cards: usize,
    #[cfg(windows)]
    last_visible: bool,
    #[cfg(windows)]
    attach_logged: bool,
    /// Linux toast window handle while a card is active. Opened on demand and
    /// closed when idle so no window maps at boot or takes focus.
    window: Option<WindowHandle<NoticeToastView>>,
    opening: bool,
    retry_after_ms: i64,
}

impl NoticeToastView {
    pub fn new(reduce_motion: bool) -> Self {
        Self {
            queue: ToastQueue::default(),
            reduce_motion,
            #[cfg(windows)]
            hwnd: 0,
            animating: false,
            quiet: false,
            quiet_rx: None,
            last_quiet_check_ms: 0,
            last_tick_ms: 0,
            #[cfg(windows)]
            last_placed_cards: usize::MAX,
            #[cfg(windows)]
            last_visible: false,
            #[cfg(windows)]
            attach_logged: false,
            window: None,
            opening: false,
            retry_after_ms: 0,
        }
    }

    pub fn set_reduce_motion(&mut self, reduce_motion: bool) {
        self.reduce_motion = reduce_motion;
    }

    /// True while a card is shown or waiting (keeps the tick loop active).
    pub fn has_work(&self) -> bool {
        self.queue.has_work()
    }

    /// Add new notices from the AppView watcher and make sure the animation
    /// task is running. Does not touch `notices.seen`; AppView owns the cursor.
    pub fn push(&mut self, notices: Vec<Notice>, cx: &mut Context<Self>) {
        if notices.is_empty() {
            return;
        }
        // Before the first card shows, check the same quiet rule as the native
        // toast once. Later checks run in the background so the slide/fade
        // stays smooth. A fullscreen game/app is held, never shown over.
        if !self.animating {
            self.quiet = crate::notify::desktop_quiet();
            self.quiet_rx = None;
            self.last_quiet_check_ms = crate::util::now_ms();
        }
        self.queue.push(notices);
        if !self.animating {
            self.animating = true;
            self.spawn_animation(cx);
        }
    }

    fn spawn_animation(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let alive = match this.update(cx, |view, cx| view.advance(cx)) {
                    Ok(v) => v,
                    Err(_) => break,
                };
                if !alive {
                    break;
                }
                let wait = this
                    .update(cx, |view, _| {
                        if view.quiet || view.queue.active.is_empty() {
                            80
                        } else {
                            16
                        }
                    })
                    .unwrap_or(16);
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
            }
        })
        .detach();
    }

    #[cfg(windows)]
    fn attach_window(&mut self) {
        let hwnd = win::find_toast_window();
        if hwnd == 0 {
            return;
        }
        win::configure(hwnd);
        self.hwnd = hwnd;
        self.last_placed_cards = usize::MAX;
        self.last_visible = false;
        if !self.attach_logged {
            self.attach_logged = true;
            crate::log::log_line(
                crate::log::Level::Info,
                "notice",
                "drawn toast window ready (no focus, click-through, topmost)",
            );
        }
    }

    #[cfg(windows)]
    fn place_native_window(&mut self, cards: usize, want_visible: bool) {
        win::place(self.hwnd, cards, want_visible);
    }

    /// Linux: open the toast window only when a card is active, already
    /// placed in the bottom-right corner. `WindowKind::PopUp` is an X11
    /// override-redirect window, so the window manager never focuses it.
    fn open_linux_window(&mut self, cx: &mut Context<Self>) {
        if cfg!(windows) || self.window.is_some() || self.opening {
            return;
        }
        self.opening = true;
        let primary = cx.primary_display();
        let bounds = match primary {
            Some(display) => {
                let b = display.visible_bounds();
                bottom_right_bounds(b.origin.x + b.size.width, b.origin.y + b.size.height)
            }
            None => bottom_right_bounds(px(1920.0), px(1040.0)),
        };
        let toast = cx.entity();
        let task = cx.open_window(toast_options(bounds), move |window, _cx| {
            // Wayland can make the card click-through; X11 ignores this call.
            window.set_input_region(Some(&[]));
            toast.clone()
        });
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.opening = false;
                match result {
                    Ok(handle) => {
                        view.window = Some(handle);
                        crate::log::log_line(
                            crate::log::Level::Info,
                            "notice",
                            "drawn toast window opened in the bottom-right corner (Linux, no focus)",
                        );
                        if !view.linux_wants_window() {
                            view.close_linux_window(cx);
                        } else {
                            cx.notify();
                        }
                    }
                    Err(err) => {
                        view.retry_after_ms = crate::util::now_ms() + 5_000;
                        crate::log::log_line(
                            crate::log::Level::Error,
                            "notice",
                            &format!("drawn toast window failed to open: {err}"),
                        );
                    }
                }
            });
        })
        .detach();
    }

    fn linux_wants_window(&self) -> bool {
        !self.quiet && !self.queue.active.is_empty()
    }

    fn close_linux_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.window.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    /// One animation step. Returns false when no card is active or waiting.
    fn advance(&mut self, cx: &mut Context<Self>) -> bool {
        #[cfg(windows)]
        if self.hwnd == 0 {
            self.attach_window();
        }
        let now = crate::util::now_ms();
        let dt = if self.last_tick_ms == 0 {
            0
        } else {
            now.saturating_sub(self.last_tick_ms).clamp(0, 250)
        };
        self.last_tick_ms = now;
        self.poll_quiet(now);
        let shown = self.queue.step(dt, self.quiet);
        for notice in &shown {
            crate::log::log_line(
                crate::log::Level::Info,
                "notice",
                &format!(
                    "toast: {} | {} | {} | {}",
                    notice.title(),
                    notice.kind,
                    notice.text,
                    notice.time
                ),
            );
        }
        let want_visible = !self.quiet && !self.queue.active.is_empty();
        #[cfg(windows)]
        let cards = if want_visible {
            self.queue.active.len()
        } else {
            0
        };
        if cfg!(windows) {
            #[cfg(windows)]
            if self.hwnd != 0
                && (self.last_placed_cards != cards || self.last_visible != want_visible)
            {
                self.place_native_window(cards, want_visible);
                self.last_placed_cards = cards;
                self.last_visible = want_visible;
            }
        } else if want_visible {
            if self.window.is_none() && !self.opening && now >= self.retry_after_ms {
                self.open_linux_window(cx);
            }
        } else {
            self.close_linux_window(cx);
        }
        if !self.queue.active.is_empty() {
            cx.notify();
        }
        let alive = self.queue.has_work();
        if !alive {
            self.animating = false;
        }
        alive
    }

    /// Pick up a finished background quiet check, and start a new one every
    /// ~750 ms while work is active. Uses `notify::desktop_quiet()`, the same
    /// fullscreen/game rule as the native toast, off the UI thread.
    fn poll_quiet(&mut self, now: i64) {
        if let Some(rx) = &self.quiet_rx {
            match rx.try_recv() {
                Ok(quiet) => {
                    self.quiet = quiet;
                    self.quiet_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.quiet_rx = None;
                }
            }
        }
        if self.quiet_rx.is_none() && now.saturating_sub(self.last_quiet_check_ms) >= 750 {
            self.last_quiet_check_ms = now;
            let (tx, rx) = std::sync::mpsc::channel();
            self.quiet_rx = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(crate::notify::desktop_quiet());
            });
        }
    }

    fn card(&self, index: usize, total: usize, card: &ActiveCard) -> AnyElement {
        let (alpha, slide) = card_pose(card.age_ms, card.dwell_ms, self.reduce_motion);
        let color = pc_color(&card.notice.pc);
        let title = pc_title(&card.notice.pc);
        let text = card.notice.text.clone();
        let base_top = if cfg!(windows) {
            card_top(index)
        } else {
            card_top_bottom(total, index)
        };
        let top = base_top + slide;
        div()
            .absolute()
            .left(px(PAD_LEFT))
            .top(px(top))
            .w(px(CARD_W))
            .h(px(CARD_H))
            .opacity(alpha)
            .child(
                div()
                    .relative()
                    .w_full()
                    .h_full()
                    .rounded(px(16.0))
                    .bg(hx(CARD_BG))
                    .border_1()
                    .border_color(hxa(CARD_BORDER, 0.9))
                    .shadow(vec![
                        BoxShadow::new(
                            px(0.0),
                            px(4.0),
                            Hsla {
                                h: 0.0,
                                s: 0.0,
                                l: 0.0,
                                a: 0.45,
                            },
                        )
                        .blur_radius(px(18.0)),
                    ])
                    .child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(18.0))
                            .w(px(4.0))
                            .h(px(CARD_H - 36.0))
                            .rounded(px(2.0))
                            .bg(hx(color)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .h_full()
                            .pl(px(22.0))
                            .pr(px(18.0))
                            .gap(px(5.0))
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.0))
                                    .line_height(px(14.0))
                                    .text_color(hx(color))
                                    .whitespace_nowrap()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .font_family(FONT_UI)
                                    .font_weight(FontWeight::NORMAL)
                                    .text_size(px(15.0))
                                    .line_height(px(20.0))
                                    .text_color(hx(TEXT_WHITE))
                                    .whitespace_normal()
                                    .line_clamp(2)
                                    .text_ellipsis()
                                    .child(text),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for NoticeToastView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.queue.active.len();
        let cards: Vec<AnyElement> = self
            .queue
            .active
            .iter()
            .enumerate()
            .map(|(i, card)| self.card(i, total, card))
            .collect();
        div().relative().size_full().children(cards)
    }
}

/// Fixed bottom-right bounds for the Linux toast window. The window has room
/// for three cards; cards anchor to the bottom so one or two cards sit in the
/// same corner as on Windows.
pub fn bottom_right_bounds(work_right: Pixels, work_bottom: Pixels) -> Bounds<Pixels> {
    let (w, h) = window_size(MAX_CARDS);
    Bounds {
        origin: point(work_right - px(w), work_bottom - px(h)),
        size: size(px(w), px(h)),
    }
}

/// Top of card `index` when cards anchor to the bottom of the fixed-size
/// Linux window. The bottom gap matches `window_size(cards)`.
pub fn card_top_bottom(cards: usize, index: usize) -> f32 {
    let (_, full_h) = window_size(MAX_CARDS);
    let (_, stack_h) = window_size(cards);
    card_top(index) + (full_h - stack_h)
}

fn toast_options(bounds: Bounds<Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(WINDOW_TITLE.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: None,
        ..Default::default()
    }
}

/// Open the one drawn toast window in this same process: borderless pop-up,
/// no focus, transparent background, tool window (not in Alt+Tab or the
/// taskbar), topmost. On Windows it starts off-screen and shows only when a
/// card is active. On Linux the window is opened only while a card is active,
/// already placed in the bottom-right corner, so nothing maps at boot.
pub fn open_window(toast: Entity<NoticeToastView>, cx: &mut App) {
    if !cfg!(windows) {
        return;
    }
    let (w, h) = window_size(0);
    let bounds = Bounds {
        origin: point(px(-32000.0), px(-32000.0)),
        size: size(px(w), px(h)),
    };
    // Open this view as the window's own root, NOT through `gpui_kit::open_window`:
    // that wrapper mounts the component Root plugin, which paints the light
    // theme background and window border, an opaque white box behind the cards.
    cx.open_window(toast_options(bounds), move |_window, _cx| toast.clone())
        .detach_and_log_err(cx);
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, HWND_TOPMOST, LWA_ALPHA,
        SPI_GETWORKAREA, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SWP_SHOWWINDOW, SYSTEM_PARAMETERS_INFO_ACTION, SetLayeredWindowAttributes,
        SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, WS_CAPTION, WS_CLIPCHILDREN,
        WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
    };

    use super::{WINDOW_CLASS, WINDOW_TITLE, window_size};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Find the GPU window created for the drawn toast by class and title.
    pub fn find_toast_window() -> isize {
        let class = wide(WINDOW_CLASS);
        let title = wide(WINDOW_TITLE);
        let h = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
        let h = if h.is_null() {
            unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) }
        } else {
            h
        };
        h as isize
    }

    /// No-activate, tool-window, topmost and click-through styles.
    ///
    /// The window is drawn through DirectComposition with a premultiplied
    /// swapchain, so transparent pixels show the screen behind. The toast
    /// view is the window's own root (not the component Root plugin), so
    /// nothing paints a background. `WS_EX_LAYERED | WS_EX_TRANSPARENT`
    /// makes the system skip this window under the pointer, so clicks land
    /// on the window below; alpha 255 keeps the card pixels unchanged.
    /// `WS_POPUP` removes the caption/non-client inset that a zero-style
    /// window gets, so the client area is the full card stack. Never activate.
    pub fn configure(hwnd: isize) {
        let h = hwnd as HWND;
        let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 };
        let next = ex
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_NOACTIVATE
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST;
        let style = unsafe { GetWindowLongPtrW(h, GWL_STYLE) as u32 };
        let next_style =
            (style & !(WS_CAPTION | WS_THICKFRAME)) | WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
        unsafe {
            SetWindowLongPtrW(h, GWL_EXSTYLE, next as isize);
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
            SetWindowLongPtrW(h, GWL_STYLE, next_style as isize);
            SetWindowPos(
                h,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    fn work_area() -> (i32, i32, i32, i32) {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA as SYSTEM_PARAMETERS_INFO_ACTION,
                0,
                &mut r as *mut _ as *mut c_void,
                0,
            )
        };
        if ok == 0 || r.right <= r.left || r.bottom <= r.top {
            return (0, 0, 1920, 1040);
        }
        (r.left, r.top, r.right, r.bottom)
    }

    /// Move/resize the toast window to the bottom-right corner of the work
    /// area, or hide it when idle. The window starts hidden so a restart shows
    /// no empty topmost window and blocks no clicks; it is shown only when a
    /// card is active. Never activates it.
    pub fn place(hwnd: isize, cards: usize, show: bool) {
        let h = hwnd as HWND;
        let (_left, _top, right, bottom) = work_area();
        let dpi = unsafe { GetDpiForWindow(h) };
        let scale = if dpi >= 48 { dpi as f32 / 96.0 } else { 1.0 };
        let (w, hgt) = window_size(cards);
        let pw = (w * scale).round().max(1.0) as i32;
        let ph = (hgt * scale).round().max(1.0) as i32;
        let visible = show && cards > 0;
        let (x, y) = if visible {
            (right - pw, bottom - ph)
        } else {
            (-32000, -32000)
        };
        let flags = SWP_NOACTIVATE
            | if visible {
                SWP_SHOWWINDOW
            } else {
                SWP_HIDEWINDOW
            };
        unsafe {
            SetWindowPos(h, HWND_TOPMOST, x, y, pw, ph, flags);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        APPEAR_MS, CARD_H, DWELL_LONG_MS, DWELL_MS, FADE_MS, LONG_TEXT_CHARS, MAX_CARDS, Notice,
        PAD_BOTTOM, PC_ASUS, PC_AW, PC_LEGION, SLIDE_PX, ToastQueue, bottom_right_bounds,
        card_pose, card_top, card_top_bottom, dwell_for, pc_color, pc_title, window_size,
    };
    use gpui_kit::px;

    fn notice(pc: &str, text: &str) -> Notice {
        Notice {
            time: "2026-12-28T10:00:00Z".into(),
            pc: pc.into(),
            kind: "test".into(),
            text: text.into(),
            detail: "-".into(),
        }
    }

    #[test]
    fn card_pose_fades_slides_and_respects_reduce_motion() {
        let (a0, s0) = card_pose(0, DWELL_MS, false);
        assert_eq!(a0, 0.0);
        assert_eq!(s0, SLIDE_PX);
        let (a1, s1) = card_pose(APPEAR_MS, DWELL_MS, false);
        assert!((a1 - 1.0).abs() < 0.001);
        assert!(s1.abs() < 0.001);
        let (af, sf) = card_pose(DWELL_MS + FADE_MS / 2, DWELL_MS, false);
        assert!((af - 0.5).abs() < 0.02);
        assert!(sf.abs() < 0.001);
        assert_eq!(card_pose(DWELL_MS + FADE_MS, DWELL_MS, false).0, 0.0);
        // reduce_motion: plain fade, no slide.
        assert_eq!(card_pose(0, DWELL_MS, true), (0.0, 0.0));
        assert_eq!(card_pose(APPEAR_MS / 2, DWELL_MS, true).1, 0.0);
        assert!((card_pose(APPEAR_MS / 2, DWELL_MS, true).0 - 0.5).abs() < 0.01);
    }

    #[test]
    fn long_text_stays_longer_and_card_geometry_fits_three() {
        assert_eq!(dwell_for("short"), DWELL_MS);
        assert_eq!(dwell_for(&"x".repeat(LONG_TEXT_CHARS + 1)), DWELL_LONG_MS);
        let (w, h1) = window_size(1);
        assert_eq!(w, 394.0);
        assert_eq!(h1, 22.0 + 90.0 + 12.0);
        let (_, h3) = window_size(3);
        assert_eq!(h3, 22.0 + 3.0 * 90.0 + 2.0 * 10.0 + 12.0);
        assert_eq!(card_top(0), 22.0);
        assert_eq!(card_top(2), 22.0 + 2.0 * 100.0);
        // Cards never overlap.
        assert!(card_top(1) - card_top(0) >= CARD_H);
    }

    #[test]
    fn linux_window_starts_in_the_bottom_right_and_anchors_cards_to_the_bottom() {
        let b = bottom_right_bounds(px(1920.0), px(1040.0));
        let (w, h) = window_size(MAX_CARDS);
        assert_eq!(b.origin.x, px(1920.0 - w));
        assert_eq!(b.origin.y, px(1040.0 - h));
        assert_eq!(b.size.width, px(w));
        assert_eq!(b.size.height, px(h));
        // With one or two cards the bottom card keeps the same 12 px gap.
        for cards in 1..=MAX_CARDS {
            let bottom = card_top_bottom(cards, cards - 1) + CARD_H;
            assert!((bottom - (h - PAD_BOTTOM)).abs() < 0.01);
            assert!(card_top_bottom(cards, 0) >= card_top(0));
        }
    }

    #[test]
    fn pc_colors_and_small_caps_names_are_stable() {
        assert_eq!(pc_title("asus"), "ASUS");
        assert_eq!(pc_title("aw"), "AW");
        assert_eq!(pc_title("legion"), "LEGION");
        assert_eq!(pc_title("Buffy-0"), "ASUS");
        assert_eq!(pc_color("asus"), PC_ASUS);
        assert_eq!(pc_color("aw"), PC_AW);
        assert_eq!(pc_color("legion"), PC_LEGION);
        assert_ne!(PC_ASUS, PC_AW);
        assert_ne!(PC_AW, PC_LEGION);
    }

    #[test]
    fn queue_stacks_three_oldest_top_and_fourth_waits() {
        let mut q = ToastQueue::default();
        // First card starts alone; two more join two seconds later, so the
        // oldest card finishes first and frees its slot while the others stay.
        q.push([notice("asus", "notice 1")]);
        assert_eq!(q.step(0, false).len(), 1);
        q.step(2_000, false);
        q.push((2..=4).map(|i| notice("asus", &format!("notice {i}"))));
        let shown = q.step(0, false);
        assert_eq!(
            shown.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
            ["notice 2", "notice 3"]
        );
        assert_eq!(q.active.len(), 3);
        assert_eq!(q.active[0].notice.text, "notice 1", "oldest is at top");
        assert_eq!(q.active[2].notice.text, "notice 3", "newest is at bottom");
        assert_eq!(q.pending.len(), 1, "the 4th card waits");
        // Card 1 reaches 12 s and fades for 400 ms while cards 2 and 3 stay.
        q.step(10_000, false);
        assert_eq!(q.active.len(), 3, "no slot free while card 1 fades");
        assert_eq!(q.active[0].age_ms, DWELL_MS);
        let shown = q.step(FADE_MS, false);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].text, "notice 4");
        assert_eq!(
            q.active
                .iter()
                .map(|c| c.notice.text.as_str())
                .collect::<Vec<_>>(),
            ["notice 2", "notice 3", "notice 4"]
        );
        assert!(q.pending.is_empty());
        assert!(q.has_work());
    }

    #[test]
    fn queue_holds_everything_while_quiet_and_resumes_in_order() {
        let mut q = ToastQueue::default();
        q.push([notice("aw", "held 1"), notice("legion", "held 2")]);
        assert!(q.step(100, true).is_empty());
        assert!(q.active.is_empty(), "nothing shows while quiet");
        assert_eq!(q.pending.len(), 2, "both wait in order");
        assert_eq!(q.step(0, true).len(), 0);
        let shown = q.step(0, false);
        assert_eq!(
            shown.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
            ["held 1", "held 2"]
        );
        // Active timers pause too while quiet.
        q.step(1_000, false);
        let age = q.active[0].age_ms;
        q.step(5_000, true);
        assert_eq!(q.active[0].age_ms, age);
        q.step(100, false);
        assert_eq!(q.active[0].age_ms, age + 100);
    }

    #[test]
    fn held_cards_keep_the_three_slot_limit() {
        let mut q = ToastQueue::default();
        q.push((1..=5).map(|i| notice("legion", &format!("held {i}"))));
        assert!(q.step(0, true).is_empty());
        let shown = q.step(0, false);
        assert_eq!(shown.len(), 3);
        assert_eq!(q.pending.len(), 2);
        assert_eq!(q.active[0].notice.text, "held 1");
        assert_eq!(q.active[2].notice.text, "held 3");
    }
}
