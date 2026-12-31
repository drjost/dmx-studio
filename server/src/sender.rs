//! The sender thread (ADR-0128): owns the sockets and sends the newest frame
//! of the engine, so that no node can hold a frame.

use std::net::{Ipv4Addr, UdpSocket};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use crate::engine::Frame;
use crate::output::{ListeningNode, Output, Route};

/// A change of where and how the frames are sent.
#[derive(Debug)]
pub(crate) enum Change {
    Assign(u16, Route),
    Unassign(u16),
    /// Another interface to send from, with a socket already bound to it.
    Interface(UdpSocket, Ipv4Addr),
    Enabled(bool),
    Listening(Vec<ListeningNode>),
    SparseSend(bool),
}

/// What waits for the sender: every change in order and the newest frame.
#[derive(Debug, Default)]
struct Waiting {
    changes: Vec<Change>,
    frame: Option<Arc<Frame>>,
    stop: bool,
}

/// The slot between the engine and the sender; held only to swap values.
#[derive(Debug, Default)]
struct Slot {
    waiting: Mutex<Waiting>,
    ready: Condvar,
}

impl Slot {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces a frame that was not sent yet by the newer one.
    // @req FR-1183
    fn put_frame(&self, frame: Arc<Frame>) {
        self.lock().frame = Some(frame);
        self.ready.notify_one();
    }

    /// Removes a frame that waits to be sent; the changes stay.
    // @req FR-1632
    fn drop_frame(&self) {
        self.lock().frame = None;
    }

    fn put_change(&self, change: Change) {
        self.lock().changes.push(change);
        self.ready.notify_one();
    }

    fn stop(&self) {
        self.lock().stop = true;
        self.ready.notify_one();
    }

    /// Waits for something to do and takes all of it.
    fn take(&self) -> Waiting {
        let mut waiting = self.lock();
        while waiting.frame.is_none() && waiting.changes.is_empty() && !waiting.stop {
            waiting = self
                .ready
                .wait(waiting)
                .unwrap_or_else(PoisonError::into_inner);
        }
        std::mem::take(&mut *waiting)
    }
}

/// A running sender thread; stops when dropped.
#[derive(Debug)]
pub(crate) struct Sender {
    slot: Arc<Slot>,
    thread: Option<JoinHandle<()>>,
}

impl Sender {
    // @req FR-1183
    pub(crate) fn start(mut output: Output) -> Self {
        let slot = Arc::new(Slot::default());
        let inbox = slot.clone();
        let thread = thread::Builder::new()
            .name("sender".into())
            .spawn(move || {
                loop {
                    let waiting = inbox.take();
                    for change in waiting.changes {
                        apply(&mut output, change);
                    }
                    if waiting.stop {
                        return;
                    }
                    if let Some(frame) = waiting.frame {
                        // A refused packet is counted by the output; the next
                        // frame carries the newer values.
                        let _ = output.send_at(&frame, Instant::now());
                    }
                }
            })
            .expect("start the sender thread");
        Sender {
            slot,
            thread: Some(thread),
        }
    }

    pub(crate) fn frame(&self, frame: Arc<Frame>) {
        self.slot.put_frame(frame);
    }

    /// Drops a frame the thread has not taken yet, so that a change of the
    /// targets that follows cannot send it.
    // @req FR-1632
    pub(crate) fn drop_frame(&self) {
        self.slot.drop_frame();
    }

    pub(crate) fn change(&self, change: Change) {
        self.slot.put_change(change);
    }

    /// Whether the thread still runs; it ends early only if it failed.
    pub(crate) fn runs(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.slot.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn apply(output: &mut Output, change: Change) {
    match change {
        Change::Assign(universe, route) => output.assign(universe, route),
        Change::Unassign(universe) => output.unassign(universe),
        Change::Interface(socket, local) => output.use_socket(socket, local),
        Change::Enabled(enabled) => output.set_enabled(enabled),
        Change::Listening(nodes) => output.set_listening_nodes(nodes),
        Change::SparseSend(on) => output.set_sparse_send(on),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // @req FR-1183
    #[test]
    fn the_sender_gets_the_newest_frame_without_those_it_missed() {
        let slot = Slot::default();
        let first = Arc::new(Frame::default());
        let second = Arc::new(Frame::default());
        slot.put_frame(first);
        slot.put_frame(second.clone());

        let waiting = slot.take();

        assert!(Arc::ptr_eq(&waiting.frame.unwrap(), &second));
        assert!(slot.lock().frame.is_none());
    }

    // @req FR-1632
    #[test]
    fn a_dropped_frame_is_not_sent_and_the_changes_stay() {
        let slot = Slot::default();
        slot.put_change(Change::Enabled(true));
        slot.put_frame(Arc::new(Frame::default()));

        slot.drop_frame();

        let waiting = slot.take();
        assert!(waiting.frame.is_none());
        assert!(matches!(waiting.changes[..], [Change::Enabled(true)]));
    }
}
