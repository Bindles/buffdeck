//! Event-driven live command door between the loopback HTTP control server
//! and the running app's UI thread.
//!
//! The HTTP thread pushes one request into the queue and blocks on a reply
//! channel. The app keeps one foreground task waiting on the same queue; it
//! stores its task waker, so a new command wakes the UI loop at once. Nothing
//! in this path polls or sleeps for a result.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

/// One reply from the live command handler on the UI thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveReply {
    pub ok: bool,
    /// Full result line (`- <id> | <time> | ok: <change>`); empty on an early error.
    pub line: String,
    /// Answer text saved for `ask` (and `answer`), when there is one.
    pub answer: Option<String>,
    /// Set when the app could not run the command at all (no result line).
    pub error: Option<String>,
}

struct Request {
    text: String,
    reply: SyncSender<LiveReply>,
}

struct Inner {
    queue: Mutex<VecDeque<Request>>,
    waker: Mutex<Option<Waker>>,
    active: AtomicBool,
    answered: AtomicU64,
}

/// Shared handle: cloned into `Control` and into the app foreground task.
#[derive(Clone)]
pub struct LiveDoor {
    inner: Arc<Inner>,
}

impl Default for LiveDoor {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveDoor {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                queue: Mutex::new(VecDeque::new()),
                waker: Mutex::new(None),
                active: AtomicBool::new(false),
                answered: AtomicU64::new(0),
            }),
        }
    }

    /// Called by the app when its foreground handler is ready (and when it stops).
    pub fn set_active(&self, on: bool) {
        self.inner.active.store(on, Ordering::SeqCst);
    }

    /// True while a running app is waiting on the door.
    pub fn active(&self) -> bool {
        self.inner.active.load(Ordering::SeqCst)
    }

    /// Commands answered through the door (tests and diagnostics).
    #[cfg(test)]
    pub fn answered(&self) -> u64 {
        self.inner.answered.load(Ordering::SeqCst)
    }

    /// Queue one command from the HTTP thread and wait for the app reply.
    /// The caller is woken when the app sends the reply; there is no polling.
    pub fn request(&self, text: &str, wait: Duration) -> Result<LiveReply, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut q = self.inner.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.push_back(Request {
                text: text.to_string(),
                reply: tx,
            });
        }
        if let Some(w) = self
            .inner
            .waker
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            w.wake();
        }
        match rx.recv_timeout(wait) {
            Ok(reply) => {
                self.inner.answered.fetch_add(1, Ordering::SeqCst);
                Ok(reply)
            }
            Err(RecvTimeoutError::Timeout) => Err(format!(
                "BuffDeck did not answer in {} ms",
                wait.as_millis()
            )),
            Err(RecvTimeoutError::Disconnected) => {
                Err("BuffDeck closed the command door".to_string())
            }
        }
    }

    /// Wait for the next command. The app runs this once in a long-lived
    /// foreground task; the returned future is woken by `request`.
    pub async fn next(&self) -> (String, SyncSender<LiveReply>) {
        Next { door: self.clone() }.await
    }
}

struct Next {
    door: LiveDoor,
}

impl Future for Next {
    type Output = (String, SyncSender<LiveReply>);

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let inner = &self.door.inner;
        if let Some(req) = inner
            .queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
        {
            return Poll::Ready((req.text, req.reply));
        }
        *inner.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(cx.waker().clone());
        // Re-check after storing the waker so a command pushed in between is not lost.
        if let Some(req) = inner
            .queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
        {
            return Poll::Ready((req.text, req.reply));
        }
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::{Wake, Waker};
    use std::thread;
    use std::time::Instant;

    /// Minimal executor: parks the thread until the door's waker wakes it.
    fn block_on<F: Future>(fut: F) -> F::Output {
        struct ParkWaker(thread::Thread);
        impl Wake for ParkWaker {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
            fn wake_by_ref(self: &Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = Waker::from(Arc::new(ParkWaker(thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut fut = std::pin::pin!(fut);
        loop {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(v) => return v,
                Poll::Pending => thread::park_timeout(Duration::from_millis(500)),
            }
        }
    }

    #[test]
    fn live_door_wakes_the_app_and_returns_the_reply() {
        let door = LiveDoor::new();
        assert!(!door.active());
        door.set_active(true);
        assert!(door.active());
        let d = door.clone();
        let caller = thread::spawn(move || {
            let started = Instant::now();
            let reply = d.request("show board", Duration::from_millis(900));
            (reply, started.elapsed())
        });
        // App side: the future resolves as soon as the HTTP thread pushes.
        let (text, reply) = block_on(door.next());
        assert_eq!(text, "show board");
        thread::sleep(Duration::from_millis(30));
        reply
            .send(LiveReply {
                ok: true,
                line: "- c-1 | 2026-12-24 10:00:00 | ok: view changed HOME -> BOARD".into(),
                answer: None,
                error: None,
            })
            .unwrap();
        let (reply, elapsed) = caller.join().unwrap();
        let reply = reply.unwrap();
        assert!(reply.ok);
        assert!(reply.line.contains("ok: view changed"), "{}", reply.line);
        assert!(elapsed < Duration::from_millis(500), "took {:?}", elapsed);
        assert_eq!(door.answered(), 1);
    }

    #[test]
    fn live_door_request_times_out_with_a_plain_reason() {
        let door = LiveDoor::new();
        door.set_active(true);
        let started = Instant::now();
        let err = door
            .request("board", Duration::from_millis(60))
            .unwrap_err();
        assert!(err.contains("did not answer in 60 ms"), "{}", err);
        assert!(started.elapsed() < Duration::from_millis(500));
    }
}
