use std::sync::MutexGuard;

use ck_decode::{decoder::DecoderSlot, RecordDecoder, VerifiedRecordEnvelope};
use ck_format::{PluginParser, SubrecordPolicy, WalkEvent};
use ck_io::{validate_for_publication, ReadWindow};

use crate::{
    input::{self, Framed},
    Error, Event, Failure, Position, Session, Source, Summary, MAX_WORKERS,
};

pub(super) struct Job {
    position: Position,
    framing: Framed,
    envelope: Option<VerifiedRecordEnvelope>,
    slot: DecoderSlot,
    error: Option<Failure>,
}

impl Job {
    fn decode(&mut self, files: &[Source<'_>], session: &Session) {
        if let Some(env) = &self.envelope {
            let source = files[self.position.file];
            self.error = self
                .slot
                .decode(source, env, Some(&session.token))
                .err()
                .map(Into::into);
        }
    }
}

#[derive(Default)]
pub(super) struct Gate {
    pub jobs: [Option<Job>; MAX_WORKERS],
    pub(super) batches: [Option<crate::batch::Batch>; MAX_WORKERS],
    pub(super) batch_done: [bool; MAX_WORKERS],
    pub(super) next_claim: usize,
    pub(super) available_batches: usize,
    done: [bool; MAX_WORKERS],
    failed: bool,
    pub panicked: bool,
}

impl Session {
    pub(super) fn lock(&self) -> MutexGuard<'_, Gate> {
        self.gate.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn shutdown(&self, panic: bool) {
        let mut gate = self.lock();
        gate.panicked |= panic;
        self.token.cancel();
        self.ready.notify_all();
        for signal in &self.start {
            signal.notify_all();
        }
    }

    pub(super) fn worker(&self, files: &[Source<'_>], index: usize) {
        let mut gate = self.lock();
        loop {
            if self.token.is_cancelled() {
                return;
            }
            if gate.jobs[index].is_none() || gate.done[index] {
                gate = self.start[index]
                    .wait(gate)
                    .unwrap_or_else(|e| e.into_inner());
                continue;
            }
            let mut job = gate.jobs[index].take().unwrap();
            drop(gate);
            job.decode(files, self);
            gate = self.lock();
            gate.failed |= job.error.is_some();
            gate.jobs[index] = Some(job);
            gate.done[index] = true;
            self.ready.notify_one();
        }
    }
}

pub(super) struct Queue<'a> {
    session: &'a Session,
    files: &'a [Source<'a>],
    consumer: &'a mut dyn FnMut(Event<'_>) -> bool,
    scanner: ReadWindow,
    idle: [Option<DecoderSlot>; MAX_WORKERS],
    head: usize,
    count: usize,
    expected: Position,
    summary: Summary,
}

impl<'a> Queue<'a> {
    pub fn new(
        session: &'a Session,
        files: &'a [Source<'a>],
        consumer: &'a mut dyn FnMut(Event<'_>) -> bool,
    ) -> Result<Self, Failure> {
        let cfg = session.config;
        let window =
            || ReadWindow::new_tracked(cfg.window_bytes as u64, &session.tracker, cfg.window_bytes);
        let scanner = window()?;
        let mut idle = [const { None }; MAX_WORKERS];
        for slot in &mut idle[..cfg.workers] {
            let decoder = RecordDecoder::with_budget_tracker(cfg.decode, session.tracker.clone())?;
            *slot = Some(DecoderSlot::new(decoder, window()?));
        }
        Ok(Self {
            session,
            files,
            consumer,
            scanner,
            idle,
            head: 0,
            count: 0,
            expected: Position::default(),
            summary: Summary::default(),
        })
    }

    pub fn run(&mut self) -> Result<Summary, Error> {
        let session = self.session;
        session.sample();
        for (file, source) in self.files.iter().copied().enumerate() {
            let mut pos = Position { file, event: 0 };
            self.expected = pos;
            session.check().map_err(|e| pos.error(e))?;
            validate_for_publication(source).map_err(|e| pos.error(e.into()))?;
            self.scanner.reset();
            let mut parser = PluginParser::new(
                source.len(),
                session.config.format,
                SubrecordPolicy::Deferred,
            );
            loop {
                if self.count == session.config.workers {
                    self.pop()?;
                }
                session.check().map_err(|e| pos.error(e))?;
                if self.count != 0 && session.lock().failed {
                    self.drain()?;
                }
                let frame = match input::next(session, source, &mut parser, &mut self.scanner) {
                    Ok(Some(frame)) => frame,
                    Ok(None) => break,
                    Err(e) => {
                        self.drain()?;
                        return Err(pos.error(e));
                    }
                };
                let job = self.prepare(pos, frame)?;
                self.submit(job)?;
                pos.event += 1;
            }
            self.drain()?;
            self.trim();
            validate_for_publication(source).map_err(|e| pos.error(e.into()))?;
        }
        for (file, source) in self
            .files
            .iter()
            .copied()
            .enumerate()
            .take(self.files.len().saturating_sub(1))
        {
            session
                .check()
                .map_err(|e| Position { file, event: 0 }.error(e))?;
            validate_for_publication(source)
                .map_err(|e| Position { file, event: 0 }.error(e.into()))?;
        }
        session.check().map_err(|e| self.expected.error(e))?;
        self.summary.peak_reserved = session.peak.load(std::sync::atomic::Ordering::Relaxed);
        Ok(std::mem::take(&mut self.summary))
    }

    fn trim(&mut self) {
        for slot in self.idle.iter_mut().flatten() {
            slot.release_buffers();
        }
    }

    fn tail(&self) -> usize {
        (self.head + self.count) % self.session.config.workers
    }

    fn prepare(&mut self, position: Position, framing: Framed) -> Result<Job, Error> {
        let mut slot = self.idle[self.tail()].take().unwrap();
        let envelope = if let WalkEvent::Record(record) = &framing.event {
            let source = self.files[position.file];
            let env = match VerifiedRecordEnvelope::from_source(
                &input::BufferedSource {
                    source,
                    window: &self.scanner,
                },
                record,
                Some(&self.session.token),
            ) {
                Ok(env) => env,
                Err(e) => {
                    self.drain()?;
                    return Err(position.error(e.into()));
                }
            };
            if let Err(e) = slot.reserve(&env) {
                self.session.sample();
                if !matches!(
                    e.kind,
                    ck_decode::DecodeErrorKind::Source(ck_io::SourceError::BudgetExceeded { .. })
                ) {
                    self.drain()?;
                    return Err(position.error(e.into()));
                }
                slot.release_buffers();
                self.trim();
                if self.count > 0 {
                    self.summary.pressure_drains += 1;
                    self.drain()?;
                    self.trim();
                }
                slot.reserve(&env).map_err(|e| position.error(e.into()))?;
            }
            Some(env)
        } else {
            None
        };
        self.session.sample();
        Ok(Job {
            position,
            framing,
            envelope,
            slot,
            error: None,
        })
    }

    fn submit(&mut self, mut job: Job) -> Result<(), Error> {
        let session = self.session;
        let pos = job.position;
        let index = self.tail();
        session.check().map_err(|e| pos.error(e))?;
        if session.config.workers == 1 {
            self.summary.peak_inflight = 1;
            job.decode(self.files, session);
            return self.consume(index, job);
        }
        let mut gate = session.lock();
        session.check().map_err(|e| pos.error(e))?;
        if gate.failed {
            drop(gate);
            return self.drain();
        }
        gate.done[index] = job.envelope.is_none();
        gate.jobs[index] = Some(job);
        self.count += 1;
        self.summary.peak_inflight = self.summary.peak_inflight.max(self.count);
        if !gate.done[index] {
            session.start[index].notify_one();
        }
        Ok(())
    }

    fn pop(&mut self) -> Result<(), Error> {
        let index = self.head;
        let mut gate = self.session.lock();
        while !gate.done[index] {
            self.session.check().map_err(|e| self.expected.error(e))?;
            gate = self
                .session
                .ready
                .wait(gate)
                .unwrap_or_else(|e| e.into_inner());
        }
        let job = gate.jobs[index].take().unwrap();
        gate.done[index] = false;
        drop(gate);
        self.head = (index + 1) % self.session.config.workers;
        self.count -= 1;
        self.consume(index, job)
    }

    fn drain(&mut self) -> Result<(), Error> {
        while self.count != 0 {
            self.pop()?;
        }
        Ok(())
    }

    fn consume(&mut self, index: usize, job: Job) -> Result<(), Error> {
        let pos = job.position;
        assert_eq!(self.expected, pos);
        if let Some(e) = job.error {
            return Err(pos.error(e));
        }
        let record = job
            .envelope
            .as_ref()
            .map(|_| job.slot.view().expect("completed record"));
        self.session.check().map_err(|e| pos.error(e))?;
        if !(self.consumer)(Event {
            position: pos,
            framing: &job.framing.event,
            record,
        }) {
            return Err(pos.error(Failure::ConsumerStopped));
        }
        self.session.check().map_err(|e| pos.error(e))?;
        self.idle[index] = Some(job.slot);
        self.expected.event += 1;
        self.summary.events += 1;
        self.summary.records += u64::from(job.envelope.is_some());
        Ok(())
    }
}
