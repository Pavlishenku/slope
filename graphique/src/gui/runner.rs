use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Instant;

use eframe::egui;
use slope::{
    Hooks, Model, ProbabilisticReport, Project as Study, ProjectReport, Report, Report3d, Request,
    Slope3d, StagedReport, YieldDesignReport,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    Analysis,

    Staged,

    Probabilistic,

    Sections,

    ThreeD,

    YieldDesign,
}

pub enum Input {
    Model(Box<Model>),
    Study(Box<Study>),
    Slope3d(Box<Slope3d>),
}

pub enum Done {
    Analysis(Arc<Report>),
    Staged(Arc<StagedReport>),
    Probabilistic(Arc<ProbabilisticReport>),
    Sections(Arc<ProjectReport>),
    ThreeD(Arc<Report3d>),
    YieldDesign(Arc<YieldDesignReport>),
}

enum WorkerMsg {
    Progress(f64),
    Done(std::thread::Result<Result<Done, slope::Error>>),
}

struct Job {
    rev: u64,
    section: u32,
    cancel: Arc<AtomicBool>,
    rx: Receiver<WorkerMsg>,
    started: Instant,
    progress: f64,
}

pub enum Outcome {
    Done(Done),
    Cancelled,
    Failed(slope::Error),

    Panicked(String),
}

pub struct Finished {
    pub outcome: Outcome,
    pub rev: u64,

    pub section: u32,
    pub seconds: f64,
}

#[derive(Default)]
pub struct Runner {
    job: Option<Job>,
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "?".into()
    }
}

impl Runner {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn progress(&self) -> Option<f64> {
        self.job.as_ref().map(|j| j.progress)
    }

    pub fn start(
        &mut self,
        kind: JobKind,
        input: Input,
        (rev, section): (u64, u32),
        ctx: egui::Context,
    ) -> bool {
        if self.job.is_some() {
            return false;
        }
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        std::thread::spawn(move || {
            let last = AtomicU64::new(0);
            let progress_tx = tx.clone();
            let progress_ctx = ctx.clone();
            let progress = move |p: f64| {
                let step = (p.clamp(0.0, 1.0) * 200.0) as u64;
                if step > last.load(Ordering::Relaxed) {
                    last.store(step, Ordering::Relaxed);
                    let _ = progress_tx.send(WorkerMsg::Progress(p));
                    progress_ctx.request_repaint();
                }
            };
            let request = Request {
                threads: Some(threads),
                ..Request::default()
            };
            let result = catch_unwind(AssertUnwindSafe(|| {
                let hooks = Hooks {
                    cancel: Some(&flag),
                    progress: Some(&progress),
                };
                match (kind, &input) {
                    (JobKind::Analysis, Input::Model(m)) => {
                        slope::analyze(m, &request, &hooks).map(|r| Done::Analysis(Arc::new(r)))
                    }
                    (JobKind::Staged, Input::Model(m)) => {
                        slope::analyze_staged(m, &request, &hooks)
                            .map(|r| Done::Staged(Arc::new(r)))
                    }
                    (JobKind::Probabilistic, Input::Model(m)) => {
                        slope::analyze_probabilistic(m, &request, &hooks)
                            .map(|r| Done::Probabilistic(Arc::new(r)))
                    }
                    (JobKind::Sections, Input::Study(p)) => {
                        slope::analyze_sections(p, &request, &hooks)
                            .map(|r| Done::Sections(Arc::new(r)))
                    }
                    (JobKind::ThreeD, Input::Slope3d(p)) => {
                        slope::analyze_3d(p, &request, &hooks).map(|r| Done::ThreeD(Arc::new(r)))
                    }
                    (JobKind::YieldDesign, Input::Model(m)) => {
                        slope::analyze_yield_design(m, &request, &hooks)
                            .map(|r| Done::YieldDesign(Arc::new(r)))
                    }
                    _ => Err(slope::Error::Request("job and input differ".into())),
                }
            }));
            let _ = tx.send(WorkerMsg::Done(result));
            ctx.request_repaint();
        });
        self.job = Some(Job {
            rev,
            section,
            cancel,
            rx,
            started: Instant::now(),
            progress: 0.0,
        });
        true
    }

    pub fn cancel(&self) {
        if let Some(j) = &self.job {
            j.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn poll(&mut self) -> Option<Finished> {
        let job = self.job.as_mut()?;
        loop {
            match job.rx.try_recv() {
                Ok(WorkerMsg::Progress(p)) => job.progress = p,
                Ok(WorkerMsg::Done(r)) => {
                    let outcome = match r {
                        Ok(Ok(done)) => Outcome::Done(done),
                        Ok(Err(slope::Error::Cancelled)) => Outcome::Cancelled,
                        Ok(Err(e)) => Outcome::Failed(e),
                        Err(p) => Outcome::Panicked(panic_text(p.as_ref())),
                    };
                    let f = Finished {
                        outcome,
                        rev: job.rev,
                        section: job.section,
                        seconds: job.started.elapsed().as_secs_f64(),
                    };
                    self.job = None;
                    return Some(f);
                }
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    let f = Finished {
                        outcome: Outcome::Panicked("worker lost".into()),
                        rev: job.rev,
                        section: job.section,
                        seconds: job.started.elapsed().as_secs_f64(),
                    };
                    self.job = None;
                    return Some(f);
                }
            }
        }
    }
}
