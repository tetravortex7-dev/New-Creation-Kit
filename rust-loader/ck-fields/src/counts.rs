use ck_format::FourCc;

const INLINE_COUNTS_CAP: usize = 16;

pub(crate) enum RuleCounts {
    Inline {
        buf: [u32; INLINE_COUNTS_CAP],
        len: usize,
    },
    Heap(Vec<u32>),
}

impl RuleCounts {
    pub(crate) fn new(len: usize) -> Self {
        if len <= INLINE_COUNTS_CAP {
            Self::Inline {
                buf: [0; INLINE_COUNTS_CAP],
                len,
            }
        } else {
            Self::Heap(vec![0; len])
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
    Heap(Vec<(FourCc, u32)>),
}

impl TagCounts {
    pub(crate) const fn new() -> Self {
        Self::Inline {
            buf: [(FourCc([0; 4]), 0); INLINE_COUNTS_CAP],
            len: 0,
        }
    }

    pub(crate) fn next_occurrence(&mut self, tag: FourCc) -> u32 {
        match self {
            Self::Inline { buf, len } => {
                for (existing, count) in &mut buf[..*len] {
                    if *existing == tag {
                        let current = *count;
                        *count += 1;
                        return current;
                    }
                }
                if *len < INLINE_COUNTS_CAP {
                    buf[*len] = (tag, 1);
                    *len += 1;
                    return 0;
                }
                let mut vec = Vec::with_capacity(INLINE_COUNTS_CAP + 8);
                vec.extend_from_slice(&buf[..*len]);
                vec.push((tag, 1));
                *self = Self::Heap(vec);
                0
            }
            Self::Heap(vec) => {
                for (existing, count) in vec.iter_mut() {
                    if *existing == tag {
                        let current = *count;
                        *count += 1;
                        return current;
                    }
                }
                vec.push((tag, 1));
                0
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        match self {
            Self::Inline { len, .. } => *len = 0,
            Self::Heap(vec) => vec.clear(),
        }
    }
}
