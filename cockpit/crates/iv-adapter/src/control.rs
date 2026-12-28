//! Live event delivery and cancellation for a running adapter session.

use crate::NormalizedEvent;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

#[derive(Clone)]
pub struct SessionControl {
    cancelled: Arc<AtomicBool>,
    events: Sender<NormalizedEvent>,
}

impl SessionControl {
    pub fn new() -> (Self, Receiver<NormalizedEvent>) {
        let (events, rx) = channel();
        (
            Self {
                cancelled: Arc::new(AtomicBool::new(false)),
                events,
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
}
