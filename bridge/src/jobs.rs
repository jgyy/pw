//! Work handed from the server's threads to the game's main thread, the only one Unreal's objects may be touched from.
//!
//! A request becomes a job on the queue; the main thread runs the queue at the start of its next tick, and the job
//! sends its answer back to the waiting request.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A piece of work for the main thread.
pub type Job = Box<dyn FnOnce() + Send + 'static>;

/// A queue of jobs for one thread, with a count of how often that thread came by to run it.
pub struct Queue {
    /// what the thread has yet to run, oldest first
    jobs: Mutex<VecDeque<Job>>,
    /// how many times the thread ran the queue (its frames)
    runs: AtomicU64,
    /// how many times it had when there was last something to run
    busy: AtomicU64,
}

impl Queue {
    /// An empty queue.
    pub const fn new() -> Self {
        Queue { jobs: Mutex::new(VecDeque::new()), runs: AtomicU64::new(0), busy: AtomicU64::new(0) }
    }

    /// Adds a job.
    fn push(&self, job: Job) {
        if let Ok(mut q) = self.jobs.lock() {
            q.push_back(job);
        }
    }

    /// Runs every job waiting now (jobs they add wait for the next run); answers how many ran.
    fn run_waiting(&self) -> usize {
        let jobs: Vec<Job> = self.jobs.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default();
        let n = jobs.len();
        for job in jobs {
            crate::guard("job", (), job);
        }
        n
    }

    /// Counts a frame and runs what waits. When something did, stays `linger` for what follows it, `most` in all: whoever
    /// asks one thing asks the next as soon as it has the answer, and would otherwise be told one thing a frame.
    pub fn run(&self, linger: Duration, most: Duration) -> usize {
        self.runs.fetch_add(1, Ordering::Relaxed);
        let mut ran = self.run_waiting();
        if ran == 0 {
            return 0;
        }
        self.busy.store(self.runs(), Ordering::Relaxed);
        let began = Instant::now();
        let mut last = began;
        while last.elapsed() < linger && began.elapsed() < most {
            match self.run_waiting() {
                0 => std::hint::spin_loop(),
                n => {
                    ran += n;
                    last = Instant::now();
                }
            }
        }
        ran
    }

    /// How many times the thread has run the queue since there was last something in it.
    pub fn idle(&self) -> u64 {
        self.runs().saturating_sub(self.busy.load(Ordering::Relaxed))
    }

    /// How many times the thread has run the queue.
    pub fn runs(&self) -> u64 {
        self.runs.load(Ordering::Relaxed)
    }

    /// Runs `f` on the queue's thread and waits up to `timeout` for its answer.
    pub fn ask<T: Send + 'static>(&self, timeout: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        self.push(Box::new(move || {
            let _ = tx.send(f());
        }));
        rx.recv_timeout(timeout).ok()
    }
}

/// Jobs for the game's main thread.
pub static MAIN: Queue = Queue::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_answers_through_ask() {
        static Q: Queue = Queue::new();
        let runner = std::thread::spawn(|| {
            for _ in 0..200 {
                Q.run(Duration::from_micros(100), Duration::from_millis(1));
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        assert_eq!(Q.ask(Duration::from_secs(2), || 6 * 7), Some(42));
        runner.join().unwrap();
        assert_eq!(Q.runs(), 200);
    }

    #[test]
    fn a_job_that_panics_leaves_the_queue_running() {
        static Q: Queue = Queue::new();
        Q.push(Box::new(|| panic!("a job's own")));
        Q.push(Box::new(|| {}));
        assert_eq!(Q.run(Duration::ZERO, Duration::ZERO), 2);
    }

    #[test]
    fn nothing_runs_without_the_thread() {
        assert_eq!(Queue::new().ask(Duration::from_millis(20), || 1), None);
    }

    #[test]
    fn it_is_known_how_long_nothing_was_asked() {
        static Q: Queue = Queue::new();
        let run = || Q.run(Duration::ZERO, Duration::ZERO);
        run();
        run();
        assert_eq!(Q.idle(), 2, "nothing was asked yet");
        Q.push(Box::new(|| {}));
        assert_eq!((run(), Q.idle()), (1, 0));
        run();
        assert_eq!(Q.idle(), 1);
    }
}
