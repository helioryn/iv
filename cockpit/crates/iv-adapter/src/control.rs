//! Live event delivery and cancellation for a running adapter session.

use crate::NormalizedEvent;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct SessionControl {
    cancelled: Arc<AtomicBool>,
    events: Sender<NormalizedEvent>,
    stderr: Arc<Mutex<String>>,
}

impl SessionControl {
    pub fn new() -> (Self, Receiver<NormalizedEvent>) {
        let (events, rx) = channel();
        (
            Self {
                cancelled: Arc::new(AtomicBool::new(false)),
                events,
                stderr: Arc::default(),
            },
            rx,
        )
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn emit(&self, event: NormalizedEvent) {
        let _ = self.events.send(event);
    }

    /// Store the raw tail of the harness stderr. Callers must redact it before recording.
    pub fn set_stderr_tail(&self, tail: String) {
        *self.stderr.lock().unwrap_or_else(|e| e.into_inner()) = tail;
    }

    pub fn stderr_tail(&self) -> String {
        self.stderr
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}
