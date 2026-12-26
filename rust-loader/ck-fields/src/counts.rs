use std::collections::HashMap;

use ck_format::FourCc;

use crate::error::{FieldError, FieldErrorKind};

const INLINE_COUNTS_CAP: usize = 16;

pub(crate) enum RuleCounts {
    Inline {
        buf: [u32; INLINE_COUNTS_CAP],
        len: usize,
    },
    Heap(Vec<u32>),
}

impl RuleCounts {
    pub(crate) fn new(len: usize) -> Result<Self, FieldError> {
        if len <= INLINE_COUNTS_CAP {
            Ok(Self::Inline {
                buf: [0; INLINE_COUNTS_CAP],
                len,
            })
        } else {
            let mut vec = Vec::new();
            vec.try_reserve_exact(len).map_err(|_| {
                FieldError::new(FieldErrorKind::AllocationFailed { requested: len })
            })?;
            vec.resize(len, 0);
            Ok(Self::Heap(vec))
        }
    }

    pub(crate) fn as_slice(&self) -> &[u32] {
        match self {
            Self::Inline { buf, len } => &buf[..*len],
            Self::Heap(v) => v.as_slice(),
        }
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [u32] {
        match self {
            Self::Inline { buf, len } => &mut buf[..*len],
            Self::Heap(v) => v.as_mut_slice(),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.as_mut_slice().fill(0);
    }
}

pub(crate) enum TagCounts {
    Inline {
        buf: [(FourCc, u32); INLINE_COUNTS_CAP],
        len: usize,
    },
    Heap(HashMap<FourCc, u32>),
}

impl TagCounts {
    pub(crate) const fn new() -> Self {
        Self::Inline {
            buf: [(FourCc([0; 4]), 0); INLINE_COUNTS_CAP],
            len: 0,
        }
    }

    pub(crate) fn next_occurrence(&mut self, tag: FourCc) -> Result<u32, FieldError> {
        match self {
            Self::Inline { buf, len } => {
                for (existing, count) in &mut buf[..*len] {
                    if *existing == tag {
                        let current = *count;
                        *count = current.saturating_add(1);
                        return Ok(current);
                    }
                }
                if *len < INLINE_COUNTS_CAP {
                    buf[*len] = (tag, 1);
                    *len += 1;
                    return Ok(0);
                }
                let mut map = HashMap::new();
                map.try_reserve(INLINE_COUNTS_CAP + 8).map_err(|_| {
                    FieldError::new(FieldErrorKind::AllocationFailed {
                        requested: INLINE_COUNTS_CAP + 8,
                    })
                })?;
                for &(k, v) in &buf[..*len] {
                    map.insert(k, v);
                }
                map.insert(tag, 1);
                *self = Self::Heap(map);
                Ok(0)
            }
            Self::Heap(map) => {
                if let Some(count) = map.get_mut(&tag) {
                    let current = *count;
                    *count = current.saturating_add(1);
                    return Ok(current);
                }
                map.try_reserve(1).map_err(|_| {
                    FieldError::new(FieldErrorKind::AllocationFailed {
                        requested: map.len().saturating_add(1),
                    })
                })?;
                map.insert(tag, 1);
                Ok(0)
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        match self {
            Self::Inline { len, .. } => *len = 0,
            Self::Heap(map) => map.clear(),
        }
    }
}
