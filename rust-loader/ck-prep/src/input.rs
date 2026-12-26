use ck_format::{
    BeginGroupEvent, Limits, MasterEntry, PluginParser, StepOutcome, SubrecordIter, Tes4Header,
    WalkEvent, FOURCC_MAST, RECORD_HEADER_SIZE, SUBRECORD_HEADER_SIZE,
};
use ck_io::{
    read_exact_at, BudgetLease, ByteSource, ImmutabilityGuarantee, ReadWindow, SourceError,
    SourceIdentity,
};

use crate::{Failure, Session, Source};

pub fn parser_allowance(limits: Limits) -> u64 {
    let groups = u64::from(limits.max_group_depth).max(4).next_power_of_two();
    2 * groups * size_of::<BeginGroupEvent>() as u64
}

pub struct Framed {
    pub event: WalkEvent,
    _metadata: Option<BudgetLease>,
}

fn metadata_bound(count: u64) -> u64 {
    let entries = if count == 0 {
        0
    } else {
        count.max(4).next_power_of_two()
    };
    size_of::<Tes4Header>() as u64 + (entries + entries / 2) * size_of::<MasterEntry>() as u64
}

fn tes4_metadata(session: &Session, payload: &[u8], offset: u64) -> Result<BudgetLease, Failure> {
    let tracker = &session.tracker;
    let mut bound = metadata_bound(payload.len() as u64 / SUBRECORD_HEADER_SIZE);
    if bound > tracker.remaining_bytes() {
        let mut count = 0;
        for sub in SubrecordIter::new(payload, offset) {
            session.check()?;
            let Ok(sub) = sub else { break };
            if sub.tag == FOURCC_MAST {
                count += 1;
            }
        }
        bound = metadata_bound(count);
    }
    tracker.try_reserve(bound).map_err(Into::into)
}

pub fn next(
    session: &Session,
    source: Source<'_>,
    parser: &mut PluginParser,
    window: &mut ReadWindow,
) -> Result<Option<Framed>, Failure> {
    let mut small = [0; RECORD_HEADER_SIZE as usize];
    let mut stitch = None;
    let mut metadata: Option<BudgetLease> = None;
    let mut start = window.window_start();
    let mut bytes = window.as_slice();
    if parser.record_count() == 0 {
        bytes = &[];
    }
    loop {
        session.check()?;
        match parser.next_step(start, bytes).map_err(Failure::from)? {
            StepOutcome::Finished => return Ok(None),
            StepOutcome::Event(event) => {
                if let WalkEvent::Record(r) = &event {
                    if let Some(header) = &r.tes4 {
                        let actual = size_of::<Tes4Header>()
                            + size_of::<MasterEntry>() * header.masters.capacity();
                        let lease = metadata.as_mut().expect("reserved TES4 metadata");
                        if actual as u64 > lease.bytes() {
                            return Err(Failure::BudgetExceeded {
                                requested: actual as u64,
                                available: lease.bytes(),
                                offset: 0,
                            });
                        }
                        lease.shrink_to(actual as u64);
                    }
                }
                return Ok(Some(Framed {
                    event,
                    _metadata: metadata,
                }));
            }
            StepOutcome::NeedMoreBytes(need) => {
                start = need.offset;
                let n = need.min_bytes;
                let cancel = Some(&session.token);
                if n <= window.capacity() as u64 {
                    bytes = window.load_exact(source, start, n, cancel)?;
                    if parser.record_count() != 0 {
                        start = window.window_start();
                        bytes = window.as_slice();
                    }
                } else if n <= small.len() as u64 {
                    let dst = &mut small[..n as usize];
                    read_exact_at(source, start, dst, cancel)?;
                    bytes = dst;
                } else {
                    let extra = ReadWindow::new_tracked(n, &session.tracker, n as usize)?;
                    bytes = stitch.insert(extra).load_exact(source, start, n, cancel)?;
                }
                if parser.record_count() == 0 && start == RECORD_HEADER_SIZE {
                    metadata = Some(tes4_metadata(session, bytes, start)?);
                    session.sample();
                }
            }
        }
    }
}

pub struct BufferedSource<'a> {
    pub source: Source<'a>,
    pub window: &'a ReadWindow,
}

impl ByteSource for BufferedSource<'_> {
    fn identity(&self) -> &SourceIdentity {
        self.source.identity()
    }
    fn len(&self) -> u64 {
        self.source.len()
    }
    fn guarantee(&self) -> ImmutabilityGuarantee {
        self.source.guarantee()
    }
    fn ensure_open(&self) -> Result<(), SourceError> {
        self.source.ensure_open()
    }
    fn validate_handle(&self) -> Result<(), SourceError> {
        self.source.validate_handle()
    }
    fn validate_path_target(&self) -> Result<(), SourceError> {
        self.source.validate_path_target()
    }
    fn validate_publication_coherence(&self) -> Result<(), SourceError> {
        self.source.validate_publication_coherence()
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        if self.guarantee().is_strong_for_reuse() {
            if let Some(bytes) =
                self.window
                    .slice_range(self.identity(), offset, dst.len() as u64)?
            {
                dst.copy_from_slice(bytes);
                return Ok(bytes.len());
            }
        }
        self.source.read_some_at(offset, dst)
    }
}
