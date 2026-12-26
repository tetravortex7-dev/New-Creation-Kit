use ck_io::{BudgetLease, WindowBudgetTracker};

use crate::error::{DecodeError, DecodeErrorCategory, DecodeErrorKind};
use crate::types::{map_source_err, RecordBinding};

#[derive(Debug)]
pub(crate) struct BoundedOutputBuffer {
    buf: Vec<u8>,
    tracker: Option<WindowBudgetTracker>,
    lease: Option<BudgetLease>,
}

impl BoundedOutputBuffer {
    pub(crate) const fn new(tracker: Option<WindowBudgetTracker>) -> Self {
        Self {
            buf: Vec::new(),
            tracker,
            lease: None,
        }
    }

    pub(crate) fn capacity(&self) -> usize {
        self.buf.capacity()
    }

    pub(crate) fn leased_bytes(&self) -> u64 {
        self.lease.as_ref().map_or(0, BudgetLease::bytes)
    }

    pub(crate) fn clear(&mut self) {
        self.buf.clear();
    }

    pub(crate) fn release(&mut self) {
        self.buf = Vec::new();
        if let Some(ref mut lease) = self.lease {
            lease.release();
        }
        self.lease = None;
    }

    pub(crate) fn as_slice(&self, len: usize) -> &[u8] {
        &self.buf[..len]
    }

    pub(crate) fn as_mut_slice(&mut self, len: usize) -> &mut [u8] {
        &mut self.buf[..len]
    }

    fn grow_lease_to(
        &mut self,
        target: u64,
        offset: u64,
        binding: &RecordBinding,
    ) -> Result<(), DecodeError> {
        let Some(ref tracker) = self.tracker else {
            return Ok(());
        };
        match self.lease {
            Some(ref mut lease) => {
                if target > lease.bytes() {
                    let delta = target - lease.bytes();
                    lease
                        .try_grow(delta)
                        .map_err(|e| map_source_err(e, binding, offset))?;
                }
            }
            None => {
                if target > 0 {
                    let lease = tracker
                        .try_reserve(target)
                        .map_err(|e| map_source_err(e, binding, offset))?;
                    self.lease = Some(lease);
                }
            }
        }
        Ok(())
    }

    fn rollback_lease_to(&mut self, target: u64) {
        if let Some(ref mut lease) = self.lease {
            lease.shrink_to(target);
            if lease.bytes() == 0 {
                self.lease = None;
            }
        }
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
            let prev_leased = self.leased_bytes();
            self.grow_lease_to(required_u64, offset, binding)?;

            self.buf.clear();
            if self.buf.try_reserve_exact(required).is_err() {
                self.rollback_lease_to(prev_leased);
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

            if let Err(err) = self.grow_lease_to(actual_cap, offset, binding) {
                self.release();
                return Err(err);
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
