//! Collects the requests of several processes into one batch per (mode, tool).
//!
//! Explorer starts one process per selected file. The first one keeps running and receives the
//! others through the single-instance plugin, one after another. [`Collector`] waits until no
//! request has arrived for a short time and then hands over everything it holds.

use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::args::LaunchArgs;

/// Merges the requests that share a mode and a tool, in the order they first appeared. Files
/// keep their arrival order and are listed once.
pub fn group(requests: Vec<LaunchArgs>) -> Vec<LaunchArgs> {
    let mut groups: Vec<LaunchArgs> = Vec::new();
    for request in requests {
        let found = groups.iter().position(|g| g.mode == request.mode && g.tool_id == request.tool_id);
        let index = found.unwrap_or_else(|| {
            groups.push(LaunchArgs { mode: request.mode, tool_id: request.tool_id, files: Vec::new() });
            groups.len() - 1
        });
        let target = &mut groups[index];
        for file in request.files {
            if !target.files.contains(&file) {
                target.files.push(file);
            }
        }
    }
    groups
}

struct Inner<T> {
    items: Vec<T>,
    /// When the items are handed over; moved forward by every arrival.
    deadline: Option<Instant>,
    /// The items were handed over and `flush` has not returned.
    flushing: bool,
}

pub struct Collector<T> {
    quiet: Duration,
    inner: Mutex<Inner<T>>,
    wake: Condvar,
}

impl<T> Collector<T> {
    /// `quiet` is how long nothing may arrive before the items are handed over.
    pub fn new(quiet: Duration) -> Self {
        Self { quiet, inner: Mutex::new(Inner { items: Vec::new(), deadline: None, flushing: false }), wake: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, Inner<T>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn push(&self, item: T) {
        let mut inner = self.lock();
        inner.items.push(item);
        inner.deadline = Some(Instant::now() + self.quiet);
        self.wake.notify_one();
    }

    /// `true` when no item is waiting to be handed over.
    pub fn is_empty(&self) -> bool {
        self.lock().items.is_empty()
    }

    /// `true` while `flush` is working on items that no longer count as waiting.
    pub fn is_flushing(&self) -> bool {
        self.lock().flushing
    }

    /// Hands the items over to `flush`, each time the quiet time has passed. Never returns:
    /// run it on a thread of its own. Items pushed before it starts are kept.
    pub fn run(&self, mut flush: impl FnMut(Vec<T>)) -> ! {
        let mut inner = self.lock();
        loop {
            let Some(deadline) = inner.deadline else {
                inner = self.wake.wait(inner).unwrap_or_else(|e| e.into_inner());
                continue;
            };
            let now = Instant::now();
            if now < deadline {
                inner = self.wake.wait_timeout(inner, deadline - now).unwrap_or_else(|e| e.into_inner()).0;
                continue;
            }
            inner.deadline = None;
            let items = std::mem::take(&mut inner.items);
            // set under the same lock: the items are never neither waiting nor being flushed
            inner.flushing = true;
            // `flush` may take long (it starts jobs): the lock is free so that requests keep
            // arriving, and they form the next batch.
            drop(inner);
            flush(items);
            inner = self.lock();
            inner.flushing = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::args::Mode;
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc;

    fn request(mode: Mode, tool: &str, files: &[&str]) -> LaunchArgs {
        LaunchArgs {
            mode,
            tool_id: tool.into(),
            files: files.iter().map(|f| f.to_string()).collect(),
        }
    }

    #[test]
    fn items_being_flushed_are_not_waiting_but_still_count() {
        let collector = Arc::new(Collector::new(Duration::from_millis(20)));
        let (seen, results) = mpsc::channel();
        let worker = collector.clone();
        std::thread::spawn(move || {
            let inside = worker.clone();
            worker.run(move |_items: Vec<u32>| {
                seen.send((inside.is_empty(), inside.is_flushing())).ok();
            })
        });
        assert!(!collector.is_flushing());
        collector.push(1);
        assert_eq!(results.recv_timeout(Duration::from_secs(5)).unwrap(), (true, true));
        let end = Instant::now() + Duration::from_secs(5);
        while collector.is_flushing() && Instant::now() < end {
            std::thread::yield_now();
        }
        assert!(!collector.is_flushing());
    }

    #[test]
    fn requests_of_one_mode_and_tool_become_one_group() {
        let groups = group(vec![
            request(Mode::Convert, "pdf_to_md", &["a.pdf"]),
            request(Mode::Open, "pdf_to_md", &["x.pdf"]),
            request(Mode::Convert, "md_to_pdf", &["n.md"]),
            request(Mode::Convert, "pdf_to_md", &["b.pdf", "c.pdf"]),
        ]);
        assert_eq!(
            groups,
            vec![
                request(Mode::Convert, "pdf_to_md", &["a.pdf", "b.pdf", "c.pdf"]),
                request(Mode::Open, "pdf_to_md", &["x.pdf"]),
                request(Mode::Convert, "md_to_pdf", &["n.md"]),
            ]
        );
    }

    #[test]
    fn a_file_is_listed_once_in_arrival_order() {
        let groups = group(vec![
            request(Mode::Open, "pdf_to_md", &["b.pdf", "a.pdf"]),
            request(Mode::Open, "pdf_to_md", &["a.pdf", "c.pdf", "b.pdf"]),
        ]);
        assert_eq!(groups, vec![request(Mode::Open, "pdf_to_md", &["b.pdf", "a.pdf", "c.pdf"])]);
        assert!(group(Vec::new()).is_empty());
    }

    /// Runs a collector with a short quiet time; every flush is sent through the channel.
    fn spawn(quiet_ms: u64) -> (Arc<Collector<u32>>, mpsc::Receiver<Vec<u32>>) {
        let collector = Arc::new(Collector::new(Duration::from_millis(quiet_ms)));
        let (tx, rx) = mpsc::channel();
        let worker = collector.clone();
        std::thread::spawn(move || worker.run(|items| tx.send(items).unwrap()));
        (collector, rx)
    }

    #[test]
    fn arrivals_close_together_are_flushed_once() {
        // The gaps add up to more than the quiet time, so each arrival has to move the deadline.
        // The wide margin between a gap and the quiet time is for slow CI runners, where a sleep
        // can last far longer than asked.
        let (collector, rx) = spawn(1000);
        for n in 1..=4 {
            collector.push(n);
            std::thread::sleep(Duration::from_millis(300));
        }
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), vec![1, 2, 3, 4]);
        assert!(rx.recv_timeout(Duration::from_millis(1500)).is_err());
    }

    #[test]
    fn a_later_arrival_starts_a_new_batch() {
        let (collector, rx) = spawn(50);
        collector.push(1);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), vec![1]);
        collector.push(2);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), vec![2]);
    }

    #[test]
    fn items_pushed_before_the_worker_starts_are_kept() {
        let collector = Arc::new(Collector::new(Duration::from_millis(20)));
        assert!(collector.is_empty());
        collector.push(7);
        assert!(!collector.is_empty());
        let (tx, rx) = mpsc::channel();
        let worker = collector.clone();
        std::thread::spawn(move || worker.run(|items| tx.send(items).unwrap()));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), vec![7]);
    }
}
