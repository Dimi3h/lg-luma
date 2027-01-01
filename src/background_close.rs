//! Settings › System › Close Nuvio in the background: ends Nuvio Legacy once another app has
//! been in front for `GRACE`. Measured on one TV (webOS 25): in the background it keeps
//! decoding and rendering, about one of four cores with its memory constantly swapped in, which
//! slowed every other app down. Runs on its own thread, also while Luma is in the background.
//! Nothing else is ever closed, and nothing while Nuvio is on screen, Home or a screensaver is
//! in front, or only an overlay (LG's settings, say) covers it.
use serde::Serialize;
use serde_json::Value;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// Nuvio Legacy, the native app that was measured; the web app (`space.nuvio.webos`) was not.
pub const NUVIO: &str = "space.nuvio.native.legacy";
/// How long another app must have been in front.
pub const GRACE: Duration = Duration::from_secs(30);
/// How often the foreground is read.
pub const POLL: Duration = Duration::from_secs(10);
/// Close requests while the same stretch of other apps lasts, so an app that does not end is
/// never asked forever.
pub const MAX_ATTEMPTS: u32 = 3;

/// What is on screen, from `getForegroundAppInfo` with `extraInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    /// Another app's full-screen window, without Nuvio.
    Other,
    /// Nuvio, Home, Luma, only overlays or a screensaver, or nothing known.
    Leave,
}

impl Front {
    pub fn from_reply(reply: &Value) -> Self {
        let Some(windows) = reply["foregroundAppInfo"].as_array() else {
            return Self::Leave;
        };
        let id = |window: &Value| window["appId"].as_str().unwrap_or("").to_owned();
        if windows.iter().any(|window| id(window) == NUVIO) {
            return Self::Leave;
        }
        let other = windows.iter().any(|window| {
            let id = id(window);
            window["windowType"] == "_WEBOS_WINDOW_TYPE_CARD"
                && !id.is_empty()
                && id != crate::platform::APP_ID
                && !crate::platform::is_home_id(&id)
        });
        if other { Self::Other } else { Self::Leave }
    }
}

/// `background_close` in `luma-diagnostics.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Evidence {
    /// How often Nuvio was gone after Luma asked it to close, since Luma started.
    pub closed: u32,
    pub last_closed: Option<String>,
    /// The last read or close that failed.
    pub error: Option<String>,
}

/// What the watcher needs from the TV, so its decisions can be tested without one.
pub trait Tv {
    fn front(&self) -> Result<Front, String>;
    /// Whether the TV is on without its screensaver (`getPowerState` "Active").
    fn active(&self) -> Result<bool, String>;
    fn running(&self) -> Result<bool, String>;
    fn close(&self) -> Result<(), String>;
}

pub struct Watcher {
    on: bool,
    /// Since when other apps have been in front without a break.
    away: Option<Instant>,
    attempts: u32,
    /// Nuvio does not run in this stretch (or did not end): nothing to do until it is over.
    settled: bool,
    pub evidence: Evidence,
}

impl Watcher {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            away: None,
            attempts: 0,
            settled: false,
            evidence: Evidence::default(),
        }
    }

    pub fn set(&mut self, on: bool) {
        if self.on != on {
            self.on = on;
            self.reset();
        }
    }

    fn reset(&mut self) {
        self.away = None;
        self.attempts = 0;
        self.settled = false;
    }

    pub fn check(&mut self, tv: &impl Tv, now: Instant, stamp: impl Fn() -> String) {
        if !self.on {
            return;
        }
        match self.step(tv, now, stamp) {
            Ok(()) => self.evidence.error = None,
            // Unknown is never a reason to close; the next poll tries again.
            Err(error) => self.evidence.error = Some(error),
        }
    }

    fn step(
        &mut self,
        tv: &impl Tv,
        now: Instant,
        stamp: impl Fn() -> String,
    ) -> Result<(), String> {
        if tv.front()? == Front::Leave {
            self.reset();
            return Ok(());
        }
        let away = *self.away.get_or_insert(now);
        if self.settled || now.duration_since(away) < GRACE {
            return Ok(());
        }
        if !tv.running()? {
            self.settled = true;
            if self.attempts > 0 {
                let at = stamp();
                eprintln!("Luma background close: {at} {NUVIO} ended");
                self.evidence.closed += 1;
                self.evidence.last_closed = Some(at);
            }
            return Ok(());
        }
        if self.attempts == MAX_ATTEMPTS {
            self.settled = true;
            eprintln!(
                "Luma background close: {} {NUVIO} still runs after {MAX_ATTEMPTS} requests",
                stamp()
            );
            return Ok(());
        }
        // Read again right before closing: the user may just have gone back to it.
        if !tv.active()? || tv.front()? == Front::Leave {
            return Ok(());
        }
        self.attempts += 1;
        tv.close()
    }
}

pub struct Service {
    sender: mpsc::Sender<bool>,
    pub receiver: mpsc::Receiver<Evidence>,
}

impl Service {
    pub fn spawn(on: bool, tv: impl Tv + Send + 'static) -> Self {
        let (sender, settings) = mpsc::channel();
        let (replies, receiver) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("luma-background-close".into())
            .spawn(move || {
                let mut watcher = Watcher::new(on);
                let mut sent = None;
                loop {
                    watcher.check(&tv, Instant::now(), now);
                    if sent.as_ref() != Some(&watcher.evidence) {
                        sent = Some(watcher.evidence.clone());
                        if replies.send(watcher.evidence.clone()).is_err() {
                            return;
                        }
                    }
                    match settings.recv_timeout(POLL) {
                        Ok(on) => watcher.set(on),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
            });
        Self { sender, receiver }
    }

    pub fn set_enabled(&self, on: bool) {
        let _ = self.sender.send(on);
    }
}

fn now() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}
