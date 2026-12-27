use ck_fields::LocalizedTableKind;
use ck_io::CancelToken;

#[derive(Debug, PartialEq, Eq)]
pub enum TableError {
    ShortHeader,
    SizeMismatch {
        entries: u32,
        data_bytes: u32,
        file_bytes: usize,
    },
    EntryLimit {
        entries: u32,
        limit: u32,
    },
    Allocation,
    InvalidOffset {
        row: u32,
        offset: u32,
    },
    TruncatedLength {
        offset: u32,
    },
    ZeroLength {
        offset: u32,
    },
    TruncatedValue {
        offset: u32,
        length: u32,
    },
    MissingTerminator {
        offset: u32,
    },
    InteriorNul {
        offset: u32,
    },
    Cancelled,
}

#[derive(Debug)]
struct Entry {
    id: u32,
    row: u32,
    offset: u32,
    len: u32,
}

#[derive(Debug)]
pub(crate) struct Index {
    bytes: Vec<u8>,
    payload: usize,
    prefix: usize,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableValue<'a> {
    pub directory_row: u32,
    pub data_offset: u32,
    pub bytes: &'a [u8],
}

impl<'a> TableValue<'a> {
    pub fn as_utf8(&self) -> Result<&'a str, std::str::Utf8Error> {
        std::str::from_utf8(self.bytes)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdStatus {
    Missing,
    Unique,
    DuplicateIdentical,
    Conflicting,
}

#[derive(Debug)]
pub struct IdEntries<'a> {
    index: &'a Index,
    rows: &'a [Entry],
}

impl<'a> IdEntries<'a> {
    pub fn values(&self) -> impl ExactSizeIterator<Item = TableValue<'a>> + 'a {
        let index = self.index;
        self.rows.iter().map(move |entry| index.value(entry))
    }

    pub fn status(&self) -> IdStatus {
        let mut values = self.values();
        let Some(first) = values.next() else {
            return IdStatus::Missing;
        };
        if values.len() == 0 {
            return IdStatus::Unique;
        }
        if values.all(|v| v.data_offset == first.data_offset || v.bytes == first.bytes) {
            IdStatus::DuplicateIdentical
        } else {
            IdStatus::Conflicting
        }
    }
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().expect("bounded four-byte field"))
}

fn value_len(data: &[u8], offset: usize, prefix: usize) -> Result<usize, TableError> {
    let rest = &data[offset..];
    let offset = offset as u32;
    if prefix == 0 {
        return rest
            .iter()
            .position(|&b| b == 0)
            .ok_or(TableError::MissingTerminator { offset });
    }
    let length = word(
        rest.get(..4)
            .ok_or(TableError::TruncatedLength { offset })?,
    );
    if length == 0 {
        return Err(TableError::ZeroLength { offset });
    }
    let field = rest[4..]
        .get(..length as usize)
        .ok_or(TableError::TruncatedValue { offset, length })?;
    let payload = field
        .strip_suffix(&[0])
        .ok_or(TableError::MissingTerminator { offset })?;
    if payload.contains(&0) {
        return Err(TableError::InteriorNul { offset });
    }
    Ok(payload.len())
}

impl Index {
    pub(crate) fn parse(
        bytes: Vec<u8>,
        kind: LocalizedTableKind,
        limit: u32,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, TableError> {
        let header = bytes.get(..8).ok_or(TableError::ShortHeader)?;
        let count = word(header);
        let data_bytes = word(&header[4..]);
        if u64::try_from(bytes.len()).ok() != Some(8 + 8 * u64::from(count) + u64::from(data_bytes))
        {
            return Err(TableError::SizeMismatch {
                entries: count,
                data_bytes,
                file_bytes: bytes.len(),
            });
        }
        if count > limit {
            return Err(TableError::EntryLimit {
                entries: count,
                limit,
            });
        }
        let payload = bytes.len() - data_bytes as usize;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(count as usize)
            .map_err(|_| TableError::Allocation)?;
        for (row, entry) in bytes[8..payload].chunks_exact(8).enumerate() {
            if row % 1024 == 0 {
                check_cancel(cancel)?;
            }
            entries.push(Entry {
                id: word(entry),
                row: row as u32,
                offset: word(&entry[4..]),
                len: 0,
            });
        }
        entries.sort_unstable_by_key(|e| e.offset);
        let prefix = if kind == LocalizedTableKind::Strings {
            0
        } else {
            4
        };
        let data = &bytes[payload..];
        let mut rows = entries.iter_mut().peekable();
        let mut offset = 0;
        while offset < data.len() {
            check_cancel(cancel)?;
            if let Some(row) = rows.peek() {
                if (row.offset as usize) < offset {
                    return Err(TableError::InvalidOffset {
                        row: row.row,
                        offset: row.offset,
                    });
                }
            }
            let len = value_len(data, offset, prefix)?;
            while let Some(row) = rows.next_if(|row| row.offset as usize == offset) {
                row.len = len as u32;
            }
            offset += prefix + len + 1;
        }
        if let Some(row) = rows.next() {
            return Err(TableError::InvalidOffset {
                row: row.row,
                offset: row.offset,
            });
        }
        entries.sort_unstable_by_key(|e| (e.id, e.row));
        check_cancel(cancel)?;
        Ok(Self {
            bytes,
            payload,
            prefix,
            entries,
        })
    }

    fn value(&self, entry: &Entry) -> TableValue<'_> {
        let start = self.payload + entry.offset as usize + self.prefix;
        TableValue {
            directory_row: entry.row,
            data_offset: entry.offset,
            bytes: &self.bytes[start..start + entry.len as usize],
        }
    }

    pub(crate) fn lookup(&self, id: u32) -> IdEntries<'_> {
        let start = self.entries.partition_point(|e| e.id < id);
        let tail = &self.entries[start..];
        let count = match tail {
            [first, ..] if first.id != id => 0,
            [_, second, ..] if second.id == id => tail.partition_point(|e| e.id == id),
            [] => 0,
            _ => 1,
        };
        IdEntries {
            index: self,
            rows: &tail[..count],
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

pub(crate) fn check_cancel(cancel: Option<&CancelToken>) -> Result<(), TableError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        Err(TableError::Cancelled)
    } else {
        Ok(())
    }
}
