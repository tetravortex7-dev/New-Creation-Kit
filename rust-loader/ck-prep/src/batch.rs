use crate::{
    input::{self, Framed},
    Error, Event, Failure, Position, Session, Source, Summary,
};
use ck_decode::{decoder::MemoryBatchRecord, RecordDecoder, VerifiedRecordEnvelope};
use ck_format::{PluginParser, SubrecordPolicy, WalkEvent};
use ck_io::{
    concrete_memory_source, validate_for_publication, BudgetLease, ReadWindow, SourceError,
};

struct Item {
    position: Position,
    framing: Framed,
    record: Option<MemoryBatchRecord>,
}

pub(super) struct Batch {
    items: Vec<Item>,
    _lease: BudgetLease,
    failure: Option<Error>,
}
impl Batch {
    fn new(session: &Session, n: usize) -> Result<Self, Failure> {
        let bytes = (n * size_of::<Item>()) as u64;
        let mut lease = session.tracker.try_reserve(bytes)?;
        let mut items = Vec::new();
        items
            .try_reserve_exact(n)
            .map_err(|_| SourceError::AllocationFailed {
                requested: bytes as usize,
            })?;
        let actual = (items.capacity() * size_of::<Item>()) as u64;
        if actual > bytes {
            lease.try_grow(actual - bytes)?;
        }
        Ok(Self {
            items,
            _lease: lease,
            failure: None,
        })
    }
    fn decode(&mut self, decoder: &mut RecordDecoder, files: &[Source<'_>], session: &Session) {
        for item in &mut self.items {
            let pos = item.position;
            if let Err(e) = session.check() {
                self.failure = Some(pos.error(e));
                break;
            }
            if let Some(record) = &mut item.record {
                let source =
                    concrete_memory_source(files[pos.file]).expect("admitted concrete source");
                if let Err(e) = record.decode(decoder, source, Some(&session.token)) {
                    self.failure = Some(pos.error(e.into()));
                    break;
                }
            }
        }
    }
}

impl Session {
    pub(super) fn batch_worker(&self, files: &[Source<'_>]) {
        let mut decoder = match RecordDecoder::new(self.config.decode) {
            Ok(d) => d,
            Err(_) => {
                self.shutdown(true);
                return;
            }
        };
        let mut gate = self.lock();
        loop {
            while gate.available_batches == 0 && !self.token.is_cancelled() {
                gate = self.start[0].wait(gate).unwrap_or_else(|e| e.into_inner());
            }
            if self.token.is_cancelled() {
                return;
            }
            let index = gate.next_claim;
            let mut batch = gate.batches[index].take().expect("available FIFO range");
            gate.next_claim = (index + 1) % self.config.workers;
            gate.available_batches -= 1;
            drop(gate);
            batch.decode(&mut decoder, files, self);
            gate = self.lock();
            gate.batches[index] = Some(batch);
            gate.batch_done[index] = true;
            self.ready.notify_one();
        }
    }
}

pub(super) struct BatchQueue<'a> {
    session: &'a Session,
    files: &'a [Source<'a>],
    consumer: &'a mut dyn FnMut(Event<'_>) -> bool,
    scanner: ReadWindow,
    preparer: RecordDecoder,
    head: usize,
    count: usize,
    inflight: usize,
    expected: Position,
    summary: Summary,
}
impl<'a> BatchQueue<'a> {
    pub(super) fn new(
        session: &'a Session,
        files: &'a [Source<'a>],
        consumer: &'a mut dyn FnMut(Event<'_>) -> bool,
    ) -> Result<Self, Failure> {
        let scanner = ReadWindow::new_tracked(
            session.config.window_bytes as u64,
            &session.tracker,
            session.config.window_bytes,
        )?;
        let preparer = RecordDecoder::new(session.config.decode)?;
        Ok(Self {
            session,
            files,
            consumer,
            scanner,
            preparer,
            head: 0,
            count: 0,
            inflight: 0,
            expected: Position::default(),
            summary: Summary::default(),
        })
    }
    fn allocate(&mut self, pos: Position, capacity: usize) -> Result<Batch, Error> {
        match Batch::new(self.session, capacity) {
            Ok(b) => Ok(b),
            Err(e) if budget(&e) && self.count > 0 => {
                self.summary.pressure_drains += 1;
                self.drain()?;
                Batch::new(self.session, capacity)
                    .or_else(|e| {
                        if capacity > 1 && budget(&e) {
                            Batch::new(self.session, 1)
                        } else {
                            Err(e)
                        }
                    })
                    .map_err(|e| pos.error(e))
            }
            Err(e) if budget(&e) && capacity > 1 => {
                Batch::new(self.session, 1).map_err(|e| pos.error(e))
            }
            Err(e) => {
                self.drain()?;
                Err(pos.error(e))
            }
        }
    }
    fn flush(&mut self, pending: &mut Option<Batch>) -> Result<(), Error> {
        if let Some(batch) = pending.take() {
            if !batch.items.is_empty() {
                self.submit(batch)?;
            }
        }
        Ok(())
    }
    pub(super) fn run(&mut self) -> Result<Summary, Error> {
        let session = self.session;
        session.sample();
        for (file, source) in self.files.iter().copied().enumerate() {
            let mem = concrete_memory_source(source).expect("concrete source");
            let mut pos = Position { file, event: 0 };
            self.expected = pos;
            let mut pending = None;
            validate_for_publication(source).map_err(|e| pos.error(e.into()))?;
            self.scanner.reset();
            let mut parser = PluginParser::new(
                source.len(),
                session.config.format,
                SubrecordPolicy::Deferred,
            );
            loop {
                session.check().map_err(|e| pos.error(e))?;
                if pending.is_none() && self.count == session.config.workers {
                    self.pop()?;
                }
                let frame = match input::next(session, source, &mut parser, &mut self.scanner) {
                    Ok(Some(f)) => f,
                    Ok(None) => break,
                    Err(e) => {
                        self.flush(&mut pending)?;
                        self.drain()?;
                        return Err(pos.error(e));
                    }
                };
                let record = if let WalkEvent::Record(r) = &frame.event {
                    let env = match VerifiedRecordEnvelope::from_memory_source(mem, r) {
                        Ok(e) => e,
                        Err(e) => {
                            self.flush(&mut pending)?;
                            self.drain()?;
                            return Err(pos.error(e.into()));
                        }
                    };
                    let binding = env.binding();
                    let bytes = binding.payload_span.len.max(
                        binding
                            .compressed_envelope
                            .map_or(0, |e| u64::from(e.declared_uncompressed_size)),
                    );
                    let huge =
                        bytes > session.config.budget_bytes / (session.config.workers as u64 * 2);
                    if huge {
                        self.flush(&mut pending)?;
                        self.drain()?;
                    }
                    let reservation = self
                        .preparer
                        .reserve_memory_record(env.clone(), &session.tracker);
                    let result = match reservation {
                        Err(e) if budget(&Failure::from(e.clone())) => {
                            self.flush(&mut pending)?;
                            self.summary.pressure_drains += 1;
                            self.drain()?;
                            self.preparer.reserve_memory_record(env, &session.tracker)
                        }
                        other => other,
                    };
                    match result {
                        Ok(r) => Some((r, huge)),
                        Err(e) => {
                            self.flush(&mut pending)?;
                            self.drain()?;
                            return Err(pos.error(e.into()));
                        }
                    }
                } else {
                    None
                };
                let (record, huge) = match record {
                    Some((r, h)) => (Some(r), h),
                    None => (None, false),
                };
                if pending.is_none() {
                    pending =
                        Some(self.allocate(pos, if huge { 1 } else { session.config.batch_size })?);
                }
                let batch = pending.as_mut().unwrap();
                batch.items.push(Item {
                    position: pos,
                    framing: frame,
                    record,
                });
                if huge
                    || batch.items.len() >= batch.items.capacity().min(session.config.batch_size)
                {
                    self.flush(&mut pending)?;
                    if huge {
                        self.drain()?;
                    }
                }
                pos.event += 1;
            }
            self.flush(&mut pending)?;
            self.drain()?;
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
    fn submit(&mut self, mut batch: Batch) -> Result<(), Error> {
        let session = self.session;
        session.sample();
        if session.config.workers == 1 {
            self.summary.peak_inflight = self.summary.peak_inflight.max(batch.items.len());
            batch.decode(&mut self.preparer, self.files, session);
            return self.consume(batch);
        }
        if self.count == session.config.workers {
            self.pop()?;
        }
        let index = (self.head + self.count) % session.config.workers;
        let mut gate = session.lock();
        session
            .check()
            .map_err(|e| batch.items[0].position.error(e))?;
        self.inflight += batch.items.len();
        self.count += 1;
        assert!(gate.batches[index].is_none());
        assert!(!gate.batch_done[index]);
        gate.batches[index] = Some(batch);
        gate.available_batches += 1;
        self.summary.peak_inflight = self.summary.peak_inflight.max(self.inflight);
        session.start[0].notify_one();
        Ok(())
    }
    fn pop(&mut self) -> Result<(), Error> {
        let session = self.session;
        let mut gate = session.lock();
        while !gate.batch_done[self.head] {
            session.check().map_err(|e| self.expected.error(e))?;
            gate = session.ready.wait(gate).unwrap_or_else(|e| e.into_inner());
        }
        let batch = gate.batches[self.head].take().unwrap();
        gate.batch_done[self.head] = false;
        drop(gate);
        self.count -= 1;
        self.head = (self.head + 1) % session.config.workers;
        self.inflight -= batch.items.len();
        self.consume(batch)
    }
    fn drain(&mut self) -> Result<(), Error> {
        while self.count > 0 {
            self.pop()?;
        }
        Ok(())
    }
    fn consume(&mut self, mut batch: Batch) -> Result<(), Error> {
        for item in &batch.items {
            let pos = item.position;
            assert_eq!(self.expected, pos);
            if batch.failure.as_ref().is_some_and(|e| e.position == pos) {
                return Err(batch.failure.take().unwrap());
            }
            self.session.check().map_err(|e| pos.error(e))?;
            let record = item.record.as_ref().map(|r| {
                r.view(concrete_memory_source(self.files[pos.file]).unwrap())
                    .expect("decoded source-bound record")
            });
            if !(self.consumer)(Event {
                position: pos,
                framing: &item.framing.event,
                record,
            }) {
                return Err(pos.error(Failure::ConsumerStopped));
            }
            self.session.check().map_err(|e| pos.error(e))?;
            self.expected.event += 1;
            self.summary.events += 1;
            self.summary.records += u64::from(item.record.is_some());
        }
        Ok(())
    }
}
fn budget(e: &Failure) -> bool {
    matches!(
        e,
        Failure::BudgetExceeded { .. } | Failure::Source(SourceError::BudgetExceeded { .. })
    )
}
