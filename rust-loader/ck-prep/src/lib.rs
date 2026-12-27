#![forbid(unsafe_code)]

mod batch;
mod input;
mod queue;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;

use ck_decode::{DecodeError, DecodeErrorKind, DecodeLimits, DecodedRecordView};
use ck_format::{FormatError, Limits, WalkEvent};
use ck_io::{ByteSource, CancelToken, SourceError, WindowBudgetTracker};
use queue::{Gate, Queue};

pub type Source<'a> = &'a (dyn ByteSource + Sync);
const MAX_WORKERS: usize = 6;
pub const WORKER_STACK: usize = 1024 * 1024;
pub const CALLER_ALLOWANCE: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub workers: usize,
    pub batch_size: usize,
    pub window_bytes: usize,
    pub budget_bytes: u64,
    pub format: Limits,
    pub decode: DecodeLimits,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            workers: 1,
            batch_size: 1,
            window_bytes: 256 * 1024,
            budget_bytes: 16 * 1024 * 1024,
            format: Limits::default(),
            decode: DecodeLimits::default(),
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub file: usize,
    pub event: u64,
}

pub struct Event<'a> {
    pub position: Position,
    pub framing: &'a WalkEvent,
    pub record: Option<DecodedRecordView<'a>>,
}

#[derive(Debug, Default)]
pub struct Summary {
    pub events: u64,
    pub records: u64,
    pub peak_inflight: usize,
    pub peak_reserved: u64,
    pub pressure_drains: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    InvalidConfig,
    AlreadyStarted,
    Cancelled,
    ConsumerStopped,
    Spawn {
        index: usize,
        kind: std::io::ErrorKind,
    },
    WorkerPanic,
    CallerPanic,
    BudgetExceeded {
        requested: u64,
        available: u64,
        offset: u64,
    },
    Source(SourceError),
    Format(FormatError),
    Decode(DecodeError),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    pub position: Position,
    pub failure: Failure,
}

impl Position {
    fn error(self, failure: Failure) -> Error {
        Error {
            position: self,
            failure,
        }
    }
}

impl From<FormatError> for Failure {
    fn from(e: FormatError) -> Self {
        match (e.kind, e.available, e.expected) {
            (ck_format::ErrorKind::OversizedRecord, Some(requested), Some(available)) => {
                Self::BudgetExceeded {
                    requested,
                    available,
                    offset: e.offset,
                }
            }
            _ => Self::Format(e),
        }
    }
}

impl From<SourceError> for Failure {
    fn from(e: SourceError) -> Self {
        match e {
            SourceError::BudgetExceeded {
                requested,
                limit,
                offset,
            } => Self::BudgetExceeded {
                requested,
                available: limit,
                offset,
            },
            SourceError::Cancelled { .. } => Self::Cancelled,
            _ => Self::Source(e),
        }
    }
}

impl From<DecodeError> for Failure {
    fn from(e: DecodeError) -> Self {
        match e.kind {
            DecodeErrorKind::Source(s) => match Self::from(s) {
                Self::BudgetExceeded {
                    requested,
                    available,
                    ..
                } => Self::BudgetExceeded {
                    requested,
                    available,
                    offset: e.offset,
                },
                other => other,
            },
            DecodeErrorKind::Cancelled { .. } => Self::Cancelled,
            DecodeErrorKind::OutputBudgetExceeded { requested, limit }
            | DecodeErrorKind::CompressedStreamBudgetExceeded { requested, limit } => {
                Self::BudgetExceeded {
                    requested,
                    available: limit,
                    offset: e.offset,
                }
            }
            _ => Self::Decode(e),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CancelObserver {
    token: CancelToken,
}

impl CancelObserver {
    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
}

pub struct Session {
    config: Config,
    tracker: WindowBudgetTracker,
    token: CancelToken,
    started: AtomicBool,
    peak: std::sync::atomic::AtomicU64,
    gate: Mutex<Gate>,
    start: [Condvar; MAX_WORKERS],
    ready: Condvar,
    #[cfg(test)]
    fail_spawn: Option<usize>,
    #[cfg(test)]
    worker_start: Option<fn()>,
}

impl Session {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            tracker: WindowBudgetTracker::new(config.budget_bytes),
            token: CancelToken::new(),
            started: AtomicBool::new(false),
            peak: Default::default(),
            gate: Mutex::default(),
            start: std::array::from_fn(|_| Condvar::new()),
            ready: Condvar::new(),
            #[cfg(test)]
            fail_spawn: None,
            #[cfg(test)]
            worker_start: None,
        }
    }

    pub fn reserved_bytes(&self) -> u64 {
        self.tracker.in_use_bytes()
    }

    fn sample(&self) {
        self.peak
            .fetch_max(self.reserved_bytes(), Ordering::Relaxed);
    }

    pub fn cancel(&self) {
        self.shutdown(false);
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    pub fn cancel_observer(&self) -> CancelObserver {
        CancelObserver {
            token: self.token.clone(),
        }
    }

    fn check(&self) -> Result<(), Failure> {
        if self.token.is_cancelled() {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }

    pub fn run(
        &self,
        files: &[Source<'_>],
        mut consumer: impl FnMut(Event<'_>) -> bool,
    ) -> Result<Summary, Error> {
        let origin = Position::default();
        if self.started.swap(true, Ordering::AcqRel) {
            return Err(origin.error(Failure::AlreadyStarted));
        }
        let w = self.config.workers;
        if !matches!(w, 1 | 2 | 4 | 6) || self.config.window_bytes == 0 {
            return Err(origin.error(Failure::InvalidConfig));
        }
        let batched = self.config.batch_size > 1;
        if !matches!(self.config.batch_size, 1 | 8 | 32 | 64 | 128 | 256)
            || (batched
                && files
                    .iter()
                    .any(|s| ck_io::concrete_memory_source(*s).is_none()))
        {
            return Err(origin.error(Failure::InvalidConfig));
        }
        self.check().map_err(|e| origin.error(e))?;
        let threads = if w == 1 { 0 } else { w };
        let reserve = CALLER_ALLOWANCE
            + (threads * WORKER_STACK + size_of::<Self>()) as u64
            + input::parser_allowance(self.config.format)
            + if batched {
                (threads.max(1) + 1) as u64 * ck_decode::ZLIB_DECODER_WORKING_BYTES
            } else {
                0
            };
        let _base = self
            .tracker
            .try_reserve(reserve)
            .map_err(|e| origin.error(e.into()))?;
        let result = catch_unwind(AssertUnwindSafe(|| {
            enum Runner<'a> {
                Single(Queue<'a>),
                Batched(batch::BatchQueue<'a>),
            }
            let mut runner = if batched {
                Runner::Batched(
                    batch::BatchQueue::new(self, files, &mut consumer)
                        .map_err(|e| origin.error(e))?,
                )
            } else {
                Runner::Single(Queue::new(self, files, &mut consumer).map_err(|e| origin.error(e))?)
            };
            let mut run = || match &mut runner {
                Runner::Single(q) => q.run(),
                Runner::Batched(q) => q.run(),
            };
            if threads == 0 {
                return run();
            }
            thread::scope(|scope| {
                let mut workers = Workers {
                    session: self,
                    handles: Default::default(),
                };
                for i in 0..threads {
                    self.check().map_err(|e| origin.error(e))?;
                    #[cfg(test)]
                    if self.fail_spawn == Some(i) {
                        return Err(origin.error(Failure::Spawn {
                            index: i,
                            kind: std::io::ErrorKind::Other,
                        }));
                    }
                    let handle = thread::Builder::new()
                        .stack_size(WORKER_STACK)
                        .spawn_scoped(scope, move || {
                            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| {
                                #[cfg(test)]
                                if let Some(hook) = self.worker_start {
                                    hook();
                                }
                                if batched {
                                    self.batch_worker(files)
                                } else {
                                    self.worker(files, i)
                                }
                            })) {
                                self.shutdown(true);
                                drop_panic_payload(payload);
                            }
                        })
                        .map_err(|e| {
                            origin.error(Failure::Spawn {
                                index: i,
                                kind: e.kind(),
                            })
                        })?;
                    workers.handles[i] = Some(handle);
                }
                run()
            })
        }));
        let worker_panicked = {
            let mut gate = self.lock();
            gate.jobs = Default::default();
            gate.batches = Default::default();
            gate.panicked
        };
        let outcome = result.unwrap_or_else(|payload| {
            self.cancel();
            drop_panic_payload(payload);
            Err(origin.error(Failure::CallerPanic))
        });
        if worker_panicked {
            Err(origin.error(Failure::WorkerPanic))
        } else {
            outcome
        }
    }
}

fn drop_panic_payload(payload: Box<dyn std::any::Any + Send>) {
    if let Err(nested) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
        if !nested.is::<String>() && !nested.is::<&'static str>() {
            std::mem::forget(nested);
        }
    }
}

struct Workers<'scope> {
    session: &'scope Session,
    handles: [Option<thread::ScopedJoinHandle<'scope, ()>>; MAX_WORKERS],
}

impl Drop for Workers<'_> {
    fn drop(&mut self) {
        self.session.cancel();
        for handle in self.handles.iter_mut().filter_map(Option::take) {
            if let Err(payload) = handle.join() {
                self.session.shutdown(true);
                drop_panic_payload(payload);
            }
        }
    }
}

#[cfg(test)]
mod tests;
