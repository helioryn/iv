//! Live event delivery and cancellation for a running adapter session.

use crate::NormalizedEvent;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Consumes harness stderr as it arrives and yields the tail to record.
pub trait StderrSink: Send {
    fn push(&mut self, bytes: &[u8]);
    fn finish(self: Box<Self>) -> String;
}

#[derive(Clone)]
pub struct SessionControl {
    sink: Arc<Mutex<Option<Box<dyn StderrSink>>>>,
    cancelled: Arc<AtomicBool>,
    events: Sender<NormalizedEvent>,
    stderr: Arc<Mutex<String>>,
}

impl SessionControl {
    pub fn new() -> (Self, Receiver<NormalizedEvent>) {
        let (events, rx) = channel();
        (
            Self {
                sink: Arc::default(),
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

    /// Route harness stderr through `sink`. Without a sink no stderr is kept.
    pub fn set_stderr_sink(&self, sink: Box<dyn StderrSink>) {
        *self.sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink);
    }

    pub fn take_stderr_sink(&self) -> Option<Box<dyn StderrSink>> {
        self.sink.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// Store the tail of the harness stderr.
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
