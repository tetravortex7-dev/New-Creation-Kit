use ck_io::{BudgetLease, WindowBudgetTracker};

use crate::error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};
use crate::types::{map_source_err, RecordBinding};

#[derive(Debug)]
pub(crate) struct BoundedOutputBuffer {
    buf: Vec<u8>,
    tracker: Option<WindowBudgetTracker>,
    leases: Vec<BudgetLease>,
}

impl BoundedOutputBuffer {
    pub(crate) const fn new(tracker: Option<WindowBudgetTracker>) -> Self {
        Self {
            buf: Vec::new(),
            tracker,
            leases: Vec::new(),
        }
    }

    pub(crate) fn capacity(&self) -> usize {
        self.buf.capacity()
    }

    pub(crate) fn leased_bytes(&self) -> u64 {
        self.leases.iter().map(BudgetLease::bytes).sum()
    }

    pub(crate) fn clear(&mut self) {
        self.buf.clear();
    }

    pub(crate) fn release(&mut self) {
        self.buf = Vec::new();
        self.leases.clear();
    }

    pub(crate) fn as_slice(&self, len: usize) -> &[u8] {
        &self.buf[..len]
    }

    pub(crate) fn as_mut_slice(&mut self, len: usize) -> &mut [u8] {
        &mut self.buf[..len]
    }

    pub(crate) fn prepare(
        &mut self,
        required_u64: u64,
        cap_limit: u64,
        offset: u64,
        binding: &RecordBinding,
    ) -> Result<(), DecodeError> {
        if required_u64 > cap_limit {
            return Err(DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::OutputBudgetExceeded {
                    requested: required_u64,
                    limit: cap_limit,
                },
                offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }

        if required_u64 == 0 {
            self.buf.clear();
            return Ok(());
        }

        let required = usize::try_from(required_u64).map_err(|_| {
            DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::SizeConversionOverflow {
                    value: required_u64,
                },
                offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            )
        })?;

        let old_cap = self.buf.capacity();
        if old_cap < required {
            let mut staged_lease = None;
            if let Some(ref tracker) = self.tracker {
                let already_leased = self.leased_bytes();
                if required_u64 > already_leased {
                    let delta = required_u64 - already_leased;
                    let lease = tracker
                        .try_reserve(delta)
                        .map_err(|e| map_source_err(e, binding, offset))?;
                    staged_lease = Some(lease);
                }
            }

            self.buf.clear();
            if self.buf.try_reserve_exact(required).is_err() {
                return Err(DecodeError::new(
                    DecodeErrorCategory::LimitExceeded,
                    DecodeErrorKind::AllocationFailed {
                        requested: required,
                    },
                    offset,
                )
                .with_record_context(
                    binding.record_seq,
                    binding.header.record_type,
                    binding.header.form_id,
                ));
            }

            let actual_cap = self.buf.capacity() as u64;
            if actual_cap > cap_limit {
                self.release();
                return Err(DecodeError::new(
                    DecodeErrorCategory::LimitExceeded,
                    DecodeErrorKind::OutputBudgetExceeded {
                        requested: actual_cap,
                        limit: cap_limit,
                    },
                    offset,
                )
                .with_record_context(
                    binding.record_seq,
                    binding.header.record_type,
                    binding.header.form_id,
                ));
            }

            if let Some(lease) = staged_lease {
                self.leases.push(lease);
            }
            if let Some(ref tracker) = self.tracker {
                let now_leased = self.leased_bytes();
                if actual_cap > now_leased {
                    match tracker.try_reserve(actual_cap - now_leased) {
                        Ok(extra) => self.leases.push(extra),
                        Err(err) => {
                            self.release();
                            return Err(map_source_err(err, binding, offset));
                        }
                    }
                }
            }
        }

        if self.buf.len() >= required {
            self.buf.truncate(required);
        } else {
            self.buf.resize(required, 0);
        }

        let post_cap = self.buf.capacity() as u64;
        if post_cap > cap_limit {
            self.release();
            return Err(DecodeError::new(
                DecodeErrorCategory::LimitExceeded,
                DecodeErrorKind::OutputBudgetExceeded {
                    requested: post_cap,
                    limit: cap_limit,
                },
                offset,
            )
            .with_record_context(
                binding.record_seq,
                binding.header.record_type,
                binding.header.form_id,
            ));
        }

        Ok(())
    }
}
