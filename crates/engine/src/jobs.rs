//! Background work that reports progress and can be cancelled.

use crate::error::{Error, Result};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() { Err(Error::Cancelled) } else { Ok(()) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub kind: String,
    pub title: String,
    pub state: State,
    /// 0 to 1, measured. Absent while the total is unknown.
    pub progress: Option<f64>,
    pub detail: String,
    pub elapsed: f64,
    pub error: Option<String>,
    pub result: Value,
    pub log: Vec<String>,
}

struct Entry {
    job: Job,
    cancel: Cancel,
    started: Option<Instant>,
}

type Task = Box<dyn FnOnce(&Handle) -> Result<Value> + Send>;

/// Each lane runs one job at a time in order. Exports queue in one lane, everything else shares the workers.
pub struct Jobs {
    list: Mutex<Vec<Entry>>,
    next: AtomicU64,
    waiting: Mutex<Lanes>,
    workers: AtomicU64,
}
#[derive(Default)]
struct Lanes {
    export: (bool, VecDeque<(u64, Task)>),
    general: (u64, VecDeque<(u64, Task)>),
}

pub struct Handle {
    jobs: Arc<Jobs>,
    pub id: u64,
    pub cancel: Cancel,
}
impl Handle {
    pub fn progress(&self, p: f64, detail: impl Into<String>) {
        self.edit(|j| {
            j.progress = Some(p.clamp(0.0, 1.0));
            j.detail = detail.into();
        });
    }
    pub fn detail(&self, d: impl Into<String>) {
        self.edit(|j| j.detail = d.into());
    }
    pub fn log(&self, l: impl Into<String>) {
        let l = l.into();
        log::info!("job {}: {l}", self.id);
        self.edit(|j| j.log.push(l));
    }
    fn edit(&self, f: impl FnOnce(&mut Job)) {
        if let Some(e) = self.jobs.list.lock().iter_mut().find(|e| e.job.id == self.id) {
            f(&mut e.job);
        }
    }
}

impl Jobs {
    pub fn new(workers: usize) -> Arc<Jobs> {
        Arc::new(Jobs {
            list: Mutex::default(),
            next: AtomicU64::new(1),
            waiting: Mutex::default(),
            workers: AtomicU64::new(workers.max(1) as u64),
        })
    }
    pub fn set_workers(&self, n: usize) {
        self.workers.store(n.clamp(1, 32) as u64, Ordering::Relaxed);
    }

    pub fn start(
        self: &Arc<Self>,
        kind: &str,
        title: impl Into<String>,
        task: impl FnOnce(&Handle) -> Result<Value> + Send + 'static,
    ) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let job = Job {
            id,
            kind: kind.into(),
            title: title.into(),
            state: State::Queued,
            progress: None,
            detail: String::new(),
            elapsed: 0.0,
            error: None,
            result: Value::Null,
            log: vec![],
        };
        self.list.lock().push(Entry { job, cancel: Cancel::default(), started: None });
        {
            let mut w = self.waiting.lock();
            let lane = if kind == "export" { &mut w.export.1 } else { &mut w.general.1 };
            lane.push_back((id, Box::new(task)));
        }
        self.pump();
        id
    }

    fn pump(self: &Arc<Self>) {
        let mut w = self.waiting.lock();
        if !w.export.0
            && let Some((id, t)) = w.export.1.pop_front()
        {
            w.export.0 = true;
            self.spawn(id, t, true);
        }
        while w.general.0 < self.workers.load(Ordering::Relaxed)
            && let Some((id, t)) = w.general.1.pop_front()
        {
            w.general.0 += 1;
            self.spawn(id, t, false);
        }
    }

    fn spawn(self: &Arc<Self>, id: u64, task: Task, export: bool) {
        let me = self.clone();
        std::thread::Builder::new()
            .name(format!("job-{id}"))
            .spawn(move || {
                me.run(id, task);
                let mut w = me.waiting.lock();
                if export {
                    w.export.0 = false;
                } else {
                    w.general.0 -= 1;
                }
                drop(w);
                me.pump();
            })
            .expect("start a thread");
    }

    fn run(self: &Arc<Self>, id: u64, task: Task) {
        let Some(cancel) = self.list.lock().iter_mut().find(|e| e.job.id == id).map(|e| {
            e.job.state = State::Running;
            e.started = Some(Instant::now());
            e.cancel.clone()
        }) else {
            return;
        };
        let h = Handle { jobs: self.clone(), id, cancel: cancel.clone() };
        let r = if cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(&h)))
                .unwrap_or_else(|_| Err(Error::Invalid("The job stopped because of an internal error.".into())))
        };
        if let Some(e) = self.list.lock().iter_mut().find(|e| e.job.id == id) {
            e.job.elapsed = e.started.map_or(0.0, |s| s.elapsed().as_secs_f64());
            match r {
                Ok(v) => {
                    e.job.state = State::Done;
                    e.job.progress = Some(1.0);
                    e.job.result = v;
                }
                Err(Error::Cancelled) => e.job.state = State::Cancelled,
                Err(x) => {
                    e.job.state = State::Failed;
                    e.job.error = Some(x.to_string());
                }
            }
        }
    }

    pub fn list(&self) -> Vec<Job> {
        self.list
            .lock()
            .iter()
            .map(|e| {
                let mut j = e.job.clone();
                if j.state == State::Running {
                    j.elapsed = e.started.map_or(0.0, |s| s.elapsed().as_secs_f64());
                }
                j
            })
            .collect()
    }
    pub fn get(&self, id: u64) -> Option<Job> {
        self.list().into_iter().find(|j| j.id == id)
    }
    pub fn cancel(&self, id: u64) {
        let mut l = self.list.lock();
        if let Some(e) = l.iter_mut().find(|e| e.job.id == id) {
            e.cancel.cancel();
            if e.job.state == State::Queued {
                e.job.state = State::Cancelled;
            }
        }
        drop(l);
        let mut w = self.waiting.lock();
        w.export.1.retain(|(i, _)| *i != id);
        w.general.1.retain(|(i, _)| *i != id);
    }
    pub fn cancel_all(&self) {
        for j in self.list() {
            if matches!(j.state, State::Queued | State::Running) {
                self.cancel(j.id);
            }
        }
    }
    /// Removes finished jobs from the list.
    pub fn clear(&self, id: Option<u64>) {
        self.list.lock().retain(|e| matches!(e.job.state, State::Queued | State::Running) || id.is_some_and(|i| i != e.job.id));
    }
    pub fn wait(&self, id: u64) -> Option<Job> {
        loop {
            let j = self.get(id)?;
            if !matches!(j.state, State::Queued | State::Running) {
                return Some(j);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn jobs_report_cancel_and_fail() {
        let j = Jobs::new(2);
        let ok = j.start("x", "ok", |h| {
            h.progress(0.5, "half");
            Ok(1.into())
        });
        let bad = j.start("x", "bad", |_| Err(Error::Invalid("no".into())));
        let boom = j.start("x", "panic", |_| panic!("test"));
        let long = j.start("x", "long", |h| {
            while !h.cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(2));
            }
            h.cancel.check()?;
            Ok(Value::Null)
        });
        assert_eq!(j.wait(ok).unwrap().result, 1);
        assert_eq!(j.wait(bad).unwrap().error.unwrap(), "no");
        assert_eq!(j.wait(boom).unwrap().state, State::Failed);
        j.cancel(long);
        assert_eq!(j.wait(long).unwrap().state, State::Cancelled);
    }

    #[test]
    fn exports_run_one_after_another() {
        let j = Jobs::new(4);
        let busy = Arc::new(AtomicBool::new(false));
        let ids: Vec<u64> = (0..4)
            .map(|_| {
                let b = busy.clone();
                j.start("export", "e", move |_| {
                    assert!(!b.swap(true, Ordering::SeqCst));
                    std::thread::sleep(Duration::from_millis(10));
                    b.store(false, Ordering::SeqCst);
                    Ok(Value::Null)
                })
            })
            .collect();
        j.cancel(ids[3]);
        assert!(ids[..3].iter().all(|i| j.wait(*i).unwrap().state == State::Done));
        assert_eq!(j.wait(ids[3]).unwrap().state, State::Cancelled);
    }
}
