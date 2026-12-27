//! The report thread (ADR-0128): builds the Signal flow, Channels and Live
//! value reports from a copy of the engine taken after a frame, so that no
//! report holds a frame.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

use super::{ChannelsReport, Engine, FlowQuery, FlowReport, ValuesQuery, ValuesReport};

/// The report cycle: each device gets at most one report of a kind per cycle
/// (ADR-0060).
pub const REPORT_CYCLE: Duration = Duration::from_millis(100);

/// How early a frame may start the next cycle, so that a frame due exactly one
/// cycle later is not passed over for waking a moment early.
const CYCLE_SLACK: Duration = Duration::from_millis(5);

/// A report a device asks for.
#[derive(Debug)]
pub(super) enum Request {
    Flow(FlowQuery, oneshot::Sender<FlowReport>),
    Channels(u16, oneshot::Sender<ChannelsReport>),
    Values(Box<ValuesQuery>, oneshot::Sender<ValuesReport>),
}

/// The requests of one hand-over, with the frame they are answered from.
struct Job {
    engine: Box<Engine>,
    at: Instant,
    requests: Vec<Request>,
}

#[derive(Default)]
struct Waiting {
    requests: Vec<Request>,
    job: Option<Job>,
    /// When the job that is being worked on was handed over, and how many
    /// cycles it has cost so far.
    busy: Option<(Instant, u32)>,
    /// When the last hand-over was.
    last: Option<Instant>,
    stop: bool,
}

/// What the engine, the report thread and the devices share.
#[derive(Default)]
pub(super) struct Board {
    waiting: Mutex<Waiting>,
    ready: Condvar,
    skipped: AtomicU64,
}

impl std::fmt::Debug for Board {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Board")
    }
}

impl Board {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a request for the next finished frame.
    pub(super) fn ask(&self, request: Request) {
        let mut waiting = self.lock();
        // After the stop the request is dropped, which tells the caller.
        if !waiting.stop {
            waiting.requests.push(request);
        }
    }

    /// How many report cycles were skipped because the reports of an earlier
    /// one were not finished.
    // @req FR-1185
    pub(super) fn skipped(&self) -> u64 {
        self.skipped.load(Ordering::Relaxed)
    }

    /// Whether the engine should hand a copy over after the frame at `now`:
    /// somebody asks and the last hand-over is a report cycle old. While the reports of an earlier hand-over are not finished, every
    /// cycle that passes is counted as skipped.
    // @req FR-1184, FR-1185
    pub(super) fn wants(&self, now: Instant) -> bool {
        let mut waiting = self.lock();
        if waiting.requests.is_empty() {
            return false;
        }
        let last = waiting.last;
        let Some((since, counted)) = &mut waiting.busy else {
            return last
                .is_none_or(|at| now.saturating_duration_since(at) + CYCLE_SLACK >= REPORT_CYCLE);
        };
        let due = now.saturating_duration_since(*since).as_millis() / REPORT_CYCLE.as_millis();
        let due = u32::try_from(due).unwrap_or(u32::MAX);
        if due > *counted {
            self.skipped
                .fetch_add(u64::from(due - *counted), Ordering::Relaxed);
            *counted = due;
        }
        false
    }

    /// Hands over `engine` as it was after the frame at `at`.
    pub(super) fn hand_over(&self, engine: Engine, at: Instant) {
        let mut waiting = self.lock();
        let requests = std::mem::take(&mut waiting.requests);
        waiting.job = Some(Job {
            engine: Box::new(engine),
            at,
            requests,
        });
        waiting.busy = Some((at, 0));
        waiting.last = Some(at);
        drop(waiting);
        self.ready.notify_one();
    }

    fn next(&self) -> Option<Job> {
        let mut waiting = self.lock();
        loop {
            if waiting.stop {
                return None;
            }
            if let Some(job) = waiting.job.take() {
                return Some(job);
            }
            waiting = self
                .ready
                .wait(waiting)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn done(&self) {
        self.lock().busy = None;
    }

    fn stop(&self) {
        let mut waiting = self.lock();
        waiting.stop = true;
        waiting.requests.clear();
        waiting.job = None;
        drop(waiting);
        self.ready.notify_one();
    }
}

/// Answers every request of a job; devices that watch the same are answered
/// from one report.
// @req FR-1184
fn answer(job: Job) {
    let Job {
        engine,
        at,
        requests,
    } = job;
    let mut flows: Vec<FlowReport> = Vec::new();
    let mut channels: Vec<ChannelsReport> = Vec::new();
    for request in requests {
        match request {
            Request::Flow(query, reply) => {
                let report = match flows.iter().find(|r| r.query == query) {
                    Some(report) => report.clone(),
                    None => {
                        let report = engine.flow(&query, at);
                        flows.push(report.clone());
                        report
                    }
                };
                let _ = reply.send(report);
            }
            Request::Channels(universe, reply) => {
                let report = match channels.iter().find(|r| r.universe == universe) {
                    Some(report) => report.clone(),
                    None => {
                        let report = engine.channels(universe, at);
                        channels.push(report.clone());
                        report
                    }
                };
                let _ = reply.send(report);
            }
            Request::Values(query, reply) => {
                let _ = reply.send(engine.values(&query, at));
            }
        }
    }
}

/// Answers the jobs of `board` with `answer` until it stops. A report that
/// fails loses its answers, which tells the devices that asked, but not the
/// thread: the next cycle is built again and the frames never notice.
// @req FR-1184
fn serve(board: &Board, mut answer: impl FnMut(Job)) {
    while let Some(job) = board.next() {
        let _ = panic::catch_unwind(AssertUnwindSafe(|| answer(job)));
        board.done();
    }
}

/// A running report thread; stops when dropped.
#[derive(Debug)]
pub(super) struct Reporter {
    pub(super) board: Arc<Board>,
    thread: Option<JoinHandle<()>>,
}

impl Reporter {
    pub(super) fn start(board: Arc<Board>) -> Self {
        let work = board.clone();
        let thread = thread::Builder::new()
            .name("report".into())
            .spawn(move || {
                crate::threads::lower_priority();
                serve(&work, answer);
            })
            .expect("start the report thread");
        Reporter {
            board,
            thread: Some(thread),
        }
    }
}

impl Drop for Reporter {
    fn drop(&mut self) {
        self.board.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(board: &Board) -> oneshot::Receiver<ChannelsReport> {
        let (reply, result) = oneshot::channel();
        board.ask(Request::Channels(1, reply));
        result
    }

    // @req FR-1184, FR-1185
    #[test]
    fn a_report_that_takes_long_skips_cycles_and_the_next_uses_the_newest_frame() {
        let board = Board::default();
        let start = Instant::now();
        assert!(!board.wants(start), "nobody asks");

        let _first = ask(&board);
        assert!(board.wants(start));
        board.hand_over(Engine::new(), start);
        let job = board.next().unwrap();

        // The report thread is still busy while two more cycles pass.
        let _second = ask(&board);
        for ms in [25, 75, 110, 150, 205] {
            assert!(!board.wants(start + Duration::from_millis(ms)));
        }
        assert_eq!(board.skipped(), 2);

        answer(job);
        board.done();
        assert!(board.wants(start + Duration::from_millis(225)));
    }

    // @req FR-1184
    #[test]
    fn a_report_that_fails_does_not_stop_the_reports() {
        let board = Arc::new(Board::default());
        let work = board.clone();
        let thread = thread::spawn(move || {
            let mut failed = false;
            serve(&work, |job| {
                if !std::mem::replace(&mut failed, true) {
                    panic!("a report that fails");
                }
                answer(job);
            });
        });
        let start = Instant::now();
        let first = ask(&board);
        board.hand_over(Engine::new(), start);
        assert!(
            first.blocking_recv().is_err(),
            "the failed report is dropped"
        );

        let second = ask(&board);
        let later = start + REPORT_CYCLE;
        while !board.wants(later) {
            thread::yield_now();
        }
        board.hand_over(Engine::new(), later);
        assert!(second.blocking_recv().is_ok(), "the next report comes");
        board.stop();
        thread.join().unwrap();
    }

    // @req FR-1184
    #[test]
    fn copies_are_handed_over_at_most_ten_times_a_second() {
        let board = Board::default();
        let start = Instant::now();
        let mut handed = 0;
        // A request waits at every one of 40 frames of one second.
        let mut replies = Vec::new();
        for frame in 0..40 {
            let now = start + Duration::from_millis(25) * frame;
            replies.push(ask(&board));
            if board.wants(now) {
                board.hand_over(Engine::new(), now);
                answer(board.next().unwrap());
                board.done();
                handed += 1;
            }
        }
        assert_eq!(handed, 10);
    }
}
