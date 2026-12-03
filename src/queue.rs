//! Queues (Laravel `Queue`, `Job`, `dispatch`, `queue:work`).

use std::sync::{Arc, Mutex};

/// A queued job.
pub trait Job: Send + Sync + 'static {
    fn handle(&self);
    fn name(&self) -> &str {
        std::any::type_name::<Self>()
    }
    /// Max attempts before giving up.
    fn max_attempts(&self) -> u32 {
        1
    }
}

/// A closure-based job.
pub struct ClosureJob<F: Fn() + Send + Sync + 'static>(pub F, pub String);
impl<F: Fn() + Send + Sync + 'static> Job for ClosureJob<F> {
    fn handle(&self) {
        (self.0)();
    }
    fn name(&self) -> &str {
        &self.1
    }
}

pub fn job<F: Fn() + Send + Sync + 'static>(name: &str, f: F) -> ClosureJob<F> {
    ClosureJob(f, name.to_string())
}

struct Pending {
    job: Arc<dyn Job>,
}

pub struct Queue {
    /// `sync` driver runs jobs immediately; otherwise they're queued.
    pub sync: bool,
    pending: Mutex<Vec<Pending>>,
    failed: Mutex<Vec<String>>,
}

impl Default for Queue {
    fn default() -> Self {
        Queue {
            sync: true,
            pending: Mutex::new(Vec::new()),
            failed: Mutex::new(Vec::new()),
        }
    }
}

impl Queue {
    pub fn sync() -> Self {
        Queue::default()
    }

    pub fn async_queue() -> Self {
        Queue {
            sync: false,
            pending: Mutex::new(Vec::new()),
            failed: Mutex::new(Vec::new()),
        }
    }

    /// Dispatch a job. Sync driver runs it immediately.
    pub fn dispatch<J: Job>(&self, job: J) -> usize {
        let job = Arc::new(job);
        if self.sync {
            job.handle();
            1
        } else {
            self.pending.lock().unwrap().push(Pending { job });
            1
        }
    }

    pub fn dispatch_arc(&self, job: Arc<dyn Job>) {
        if self.sync {
            job.handle();
        } else {
            self.pending.lock().unwrap().push(Pending { job });
        }
    }

    /// Dispatch a closure job.
    pub fn dispatch_fn<F: Fn() + Send + Sync + 'static>(&self, name: &str, f: F) {
        self.dispatch(job(name, f));
    }

    /// Process all queued jobs once. Returns number processed.
    pub fn work(&self) -> usize {
        let mut processed = 0;
        loop {
            let pending = {
                let mut q = self.pending.lock().unwrap();
                q.pop()
            };
            match pending {
                Some(p) => {
                    p.job.handle();
                    processed += 1;
                }
                None => break,
            }
        }
        processed
    }

    /// Number pending.
    pub fn size(&self) -> usize {
        self.pending.lock().unwrap().len()
    }

    /// Failed job names.
    pub fn failed(&self) -> Vec<String> {
        self.failed.lock().unwrap().clone()
    }

    /// Clear queue.
    pub fn flush(&self) {
        self.pending.lock().unwrap().clear();
    }
}
