use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::error::SourceError;
use crate::identity::{CancelToken, SourceGeneration, SourceIdentity, SourceInstanceId};
use crate::source::{read_exact_at, ByteSource};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowBudget {
    pub max_window_bytes: usize,
    pub max_total_bytes: u64,
}

impl WindowBudget {
    pub const fn new(max_window_bytes: usize, max_total_bytes: u64) -> Self {
        Self {
            max_window_bytes,
            max_total_bytes,
        }
    }

    pub const fn default_autonomous() -> Self {
        Self {
            max_window_bytes: 512 * 1024,
            max_total_bytes: 16 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WindowBudgetTracker {
    limit: u64,
    in_use: Arc<AtomicU64>,
}

impl WindowBudgetTracker {
    pub fn new(limit_bytes: u64) -> Self {
        Self {
            limit: limit_bytes,
            in_use: Arc::new(AtomicU64::new(0)),
        }
    }

    pub const fn limit_bytes(&self) -> u64 {
        self.limit
    }

    pub fn in_use_bytes(&self) -> u64 {
        self.in_use.load(Ordering::Acquire)
    }

    pub fn remaining_bytes(&self) -> u64 {
        self.limit.saturating_sub(self.in_use_bytes())
    }

    pub fn try_reserve(&self, bytes: u64) -> Result<BudgetLease, SourceError> {
        let mut current = self.in_use.load(Ordering::Acquire);
        loop {
            let next = match current.checked_add(bytes) {
                Some(v) if v <= self.limit => v,
                _ => {
                    return Err(SourceError::BudgetExceeded {
                        requested: bytes,
                        limit: self.limit.saturating_sub(current),
                        offset: 0,
                    });
                }
            };
            match self.in_use.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Ok(BudgetLease {
                        bytes,
                        limit: self.limit,
                        in_use: Arc::clone(&self.in_use),
                    });
                }
                Err(observed) => current = observed,
            }
        }
    }
}

#[derive(Debug)]
pub struct BudgetLease {
    bytes: u64,
    limit: u64,
    in_use: Arc<AtomicU64>,
}

impl BudgetLease {
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn try_grow(&mut self, additional: u64) -> Result<(), SourceError> {
        if additional == 0 {
            return Ok(());
        }
        let next_lease = self
            .bytes
            .checked_add(additional)
            .ok_or(SourceError::BudgetExceeded {
                requested: additional,
                limit: self
                    .limit
                    .saturating_sub(self.in_use.load(Ordering::Acquire)),
                offset: 0,
            })?;
        let mut current = self.in_use.load(Ordering::Acquire);
        loop {
            let next_total = match current.checked_add(additional) {
                Some(v) if v <= self.limit => v,
                _ => {
                    return Err(SourceError::BudgetExceeded {
                        requested: additional,
                        limit: self.limit.saturating_sub(current),
                        offset: 0,
                    });
                }
            };
            match self.in_use.compare_exchange_weak(
                current,
                next_total,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    self.bytes = next_lease;
                    return Ok(());
                }
                Err(observed) => current = observed,
            }
        }
    }

    pub fn shrink_to(&mut self, target_bytes: u64) {
        if target_bytes < self.bytes {
            let delta = self.bytes - target_bytes;
            self.in_use.fetch_sub(delta, Ordering::AcqRel);
            self.bytes = target_bytes;
        }
    }

    pub fn release(&mut self) {
        self.shrink_to(0);
    }

    fn absorb(&mut self, mut other: BudgetLease) {
        self.bytes = self.bytes.saturating_add(other.bytes);
        other.bytes = 0;
    }
}

impl Drop for BudgetLease {
    fn drop(&mut self) {
        if self.bytes > 0 {
            self.in_use.fetch_sub(self.bytes, Ordering::AcqRel);
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowStats {
    pub read_ops: u64,
    pub bytes_fetched: u64,
    pub cache_hits: u64,
    pub overlap_bytes_reused: u64,
}

#[derive(Debug)]
pub struct ReadWindow {
    buf: Vec<u8>,
    start_offset: u64,
    valid_len: usize,
    source_generation: Option<SourceGeneration>,
    source_instance: Option<SourceInstanceId>,
    source_cacheable: bool,
    lease: Option<BudgetLease>,
    stats: WindowStats,
}

impl ReadWindow {
    pub fn new(capacity: u64, budget: &WindowBudget) -> Result<Self, SourceError> {
        let effective_limit = (budget.max_window_bytes as u64).min(budget.max_total_bytes);
        let cap_usize =
            validate_window_capacity(capacity, budget.max_window_bytes, budget.max_total_bytes)?;
        let buf = allocate_zeroed_bounded(cap_usize, effective_limit)?;
        Ok(Self {
            buf,
            start_offset: 0,
            valid_len: 0,
            source_generation: None,
            source_instance: None,
            source_cacheable: false,
            lease: None,
            stats: WindowStats::default(),
        })
    }

    pub fn new_tracked(
        capacity: u64,
        tracker: &WindowBudgetTracker,
        max_window_bytes: usize,
    ) -> Result<Self, SourceError> {
        let effective_limit = (max_window_bytes as u64).min(tracker.limit_bytes());
        let cap_usize =
            validate_window_capacity(capacity, max_window_bytes, tracker.limit_bytes())?;
        let mut lease = tracker.try_reserve(capacity)?;
        let buf = allocate_zeroed_bounded(cap_usize, effective_limit)?;
        let actual_cap = buf.capacity() as u64;
        if actual_cap > capacity {
            let delta = actual_cap - capacity;
            let extra = tracker.try_reserve(delta)?;
            lease.absorb(extra);
        }
        Ok(Self {
            buf,
            start_offset: 0,
            valid_len: 0,
            source_generation: None,
            source_instance: None,
            source_cacheable: false,
            lease: Some(lease),
            stats: WindowStats::default(),
        })
    }

    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    pub fn allocated_capacity(&self) -> usize {
        self.buf.capacity()
    }

    pub fn leased_bytes(&self) -> u64 {
        self.lease.as_ref().map_or(0, BudgetLease::bytes)
    }

    pub const fn window_start(&self) -> u64 {
        self.start_offset
    }

    pub const fn valid_len(&self) -> usize {
        self.valid_len
    }

    pub fn end_offset(&self) -> u64 {
        self.start_offset.saturating_add(self.valid_len as u64)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf[..self.valid_len]
    }

    pub const fn source_generation(&self) -> Option<SourceGeneration> {
        self.source_generation
    }

    pub const fn source_instance(&self) -> Option<SourceInstanceId> {
        self.source_instance
    }

    pub const fn stats(&self) -> WindowStats {
        self.stats
    }

    pub fn reset(&mut self) {
        self.start_offset = 0;
        self.valid_len = 0;
        self.source_generation = None;
        self.source_instance = None;
        self.source_cacheable = false;
    }

    pub const fn same_source_binding(&self, identity: &SourceIdentity) -> bool {
        match (self.source_generation, self.source_instance) {
            (Some(g), Some(i)) => {
                g.raw() == identity.generation.raw() && i.raw() == identity.instance_id.raw()
            }
            _ => false,
        }
    }

    pub fn contains_range(&self, identity: &SourceIdentity, offset: u64, len: u64) -> bool {
        if !self.source_cacheable || !self.same_source_binding(identity) {
            return false;
        }
        self.offset_bounds_cover(offset, len)
    }

    fn offset_bounds_cover(&self, offset: u64, len: u64) -> bool {
        let end = match offset.checked_add(len) {
            Some(v) => v,
            None => return false,
        };
        let win_end = match self.start_offset.checked_add(self.valid_len as u64) {
            Some(v) => v,
            None => return false,
        };
        offset >= self.start_offset && end <= win_end
    }

    pub fn slice_range(
        &self,
        identity: &SourceIdentity,
        offset: u64,
        len: u64,
    ) -> Result<Option<&[u8]>, SourceError> {
        let end = offset
            .checked_add(len)
            .ok_or(SourceError::OffsetOverflow { offset, len })?;
        if !self.contains_range(identity, offset, len) {
            return Ok(None);
        }
        self.slice_checked(offset, end, len)
    }

    fn slice_checked(&self, offset: u64, end: u64, len: u64) -> Result<Option<&[u8]>, SourceError> {
        if len == 0 {
            return Ok(Some(&[]));
        }
        let rel_start = usize::try_from(offset - self.start_offset).map_err(|_| {
            SourceError::SizeConversionOverflow {
                value: offset - self.start_offset,
            }
        })?;
        let rel_end = usize::try_from(end - self.start_offset).map_err(|_| {
            SourceError::SizeConversionOverflow {
                value: end - self.start_offset,
            }
        })?;
        Ok(self.buf.get(rel_start..rel_end))
    }

    pub fn ensure_range<S: ByteSource + ?Sized>(
        &mut self,
        source: &S,
        offset: u64,
        min_bytes: u64,
        cancel: Option<&CancelToken>,
    ) -> Result<&[u8], SourceError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(SourceError::Cancelled {
                offset,
                bytes_read: 0,
            });
        }

        source.ensure_open()?;

        let req_end = offset
            .checked_add(min_bytes)
            .ok_or(SourceError::OffsetOverflow {
                offset,
                len: min_bytes,
            })?;

        let cap_u64 = self.buf.len() as u64;
        if min_bytes > cap_u64 {
            return Err(SourceError::BudgetExceeded {
                requested: min_bytes,
                limit: cap_u64,
                offset,
            });
        }

        let source_len = source.len();
        if offset > source_len || req_end > source_len {
            return Err(SourceError::OutOfBounds {
                offset,
                len: min_bytes,
                source_len,
            });
        }

        let identity = source.identity();
        let generation = identity.generation();
        let instance = identity.instance_id();
        let cacheable = source.guarantee().is_strong_for_reuse();
        let same_source = self.same_source_binding(identity);

        if !cacheable {
            self.valid_len = 0;
            self.source_generation = None;
            self.source_instance = None;
            self.source_cacheable = false;
            source.validate_handle()?;
        }

        if min_bytes == 0 {
            if cacheable
                && self.source_cacheable
                && same_source
                && self.offset_bounds_cover(offset, 0)
            {
                self.stats.cache_hits = self.stats.cache_hits.saturating_add(1);
                return Ok(&[]);
            }
            self.start_offset = offset;
            self.valid_len = 0;
            self.source_generation = Some(generation);
            self.source_instance = Some(instance);
            self.source_cacheable = cacheable;
            return Ok(&[]);
        }

        if cacheable
            && self.source_cacheable
            && same_source
            && self.offset_bounds_cover(offset, min_bytes)
        {
            self.stats.cache_hits = self.stats.cache_hits.saturating_add(1);
            return Ok(&self.buf[..self.valid_len]);
        }

        let remaining_in_source = source_len - offset;
        let target_len = usize::try_from(remaining_in_source.min(cap_u64)).map_err(|_| {
            SourceError::SizeConversionOverflow {
                value: remaining_in_source.min(cap_u64),
            }
        })?;

        let win_end = self.start_offset.checked_add(self.valid_len as u64);
        let overlap_keep =
            if cacheable && self.source_cacheable && same_source && self.valid_len > 0 {
                match win_end {
                    Some(we) if offset >= self.start_offset && offset < we => {
                        let rel = usize::try_from(offset - self.start_offset).map_err(|_| {
                            SourceError::SizeConversionOverflow {
                                value: offset - self.start_offset,
                            }
                        })?;
                        let keep = (self.valid_len - rel).min(target_len);
                        self.buf.copy_within(rel..rel + keep, 0);
                        keep
                    }
                    _ => 0,
                }
            } else {
                0
            };

        self.start_offset = offset;
        self.valid_len = 0;
        self.source_generation = None;
        self.source_instance = None;
        self.source_cacheable = false;

        let missing = target_len - overlap_keep;
        if missing > 0 {
            let read_offset =
                offset
                    .checked_add(overlap_keep as u64)
                    .ok_or(SourceError::OffsetOverflow {
                        offset,
                        len: overlap_keep as u64,
                    })?;
            read_exact_at(
                source,
                read_offset,
                &mut self.buf[overlap_keep..target_len],
                cancel,
            )?;
            self.stats.read_ops = self.stats.read_ops.saturating_add(1);
            self.stats.bytes_fetched = self.stats.bytes_fetched.saturating_add(missing as u64);
            self.stats.overlap_bytes_reused = self
                .stats
                .overlap_bytes_reused
                .saturating_add(overlap_keep as u64);
        }

        self.valid_len = target_len;
        self.source_generation = Some(generation);
        self.source_instance = Some(instance);
        self.source_cacheable = cacheable;
        Ok(&self.buf[..self.valid_len])
    }

    pub fn load_exact<S: ByteSource + ?Sized>(
        &mut self,
        source: &S,
        offset: u64,
        len: u64,
        cancel: Option<&CancelToken>,
    ) -> Result<&[u8], SourceError> {
        let identity = source.identity();
        self.ensure_range(source, offset, len, cancel)?;
        if len == 0 {
            return Ok(&[]);
        }
        let rel_start = usize::try_from(offset - self.start_offset).map_err(|_| {
            SourceError::SizeConversionOverflow {
                value: offset - self.start_offset,
            }
        })?;
        let len_usize =
            usize::try_from(len).map_err(|_| SourceError::SizeConversionOverflow { value: len })?;
        let rel_end = rel_start
            .checked_add(len_usize)
            .ok_or(SourceError::OffsetOverflow { offset, len })?;
        if !self.same_source_binding(identity) || rel_end > self.valid_len {
            return Err(SourceError::OutOfBounds {
                offset,
                len,
                source_len: source.len(),
            });
        }
        Ok(&self.buf[rel_start..rel_end])
    }
}

fn validate_window_capacity(
    capacity: u64,
    max_window_bytes: usize,
    max_total_bytes: u64,
) -> Result<usize, SourceError> {
    if capacity == 0 {
        return Err(SourceError::InvalidWindowCapacity { requested: 0 });
    }
    let effective_limit = (max_window_bytes as u64).min(max_total_bytes);
    if capacity > effective_limit {
        return Err(SourceError::BudgetExceeded {
            requested: capacity,
            limit: effective_limit,
            offset: 0,
        });
    }
    usize::try_from(capacity).map_err(|_| SourceError::SizeConversionOverflow { value: capacity })
}

fn allocate_zeroed_bounded(len: usize, max_bytes: u64) -> Result<Vec<u8>, SourceError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len)
        .map_err(|_| SourceError::AllocationFailed { requested: len })?;
    let pre_cap = buf.capacity() as u64;
    if pre_cap > max_bytes {
        return Err(SourceError::BudgetExceeded {
            requested: pre_cap,
            limit: max_bytes,
            offset: 0,
        });
    }
    buf.resize(len, 0);
    let post_cap = buf.capacity() as u64;
    if post_cap > max_bytes {
        return Err(SourceError::BudgetExceeded {
            requested: post_cap,
            limit: max_bytes,
            offset: 0,
        });
    }
    Ok(buf)
}
