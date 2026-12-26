use std::cmp::Ordering;
use std::fmt;

use ck_io::{
    read_exact_at, validate_for_publication, ByteSource, CancelToken, ImmutabilityGuarantee,
    ReadWindow, SourceError, SourceIdentity, WindowBudget,
};

use crate::ba2_types::{
    Ba2ArchiveHeader, Ba2ArchiveInfo, Ba2EntryMeta, Ba2FormatType, Ba2SupportPolicy,
    Ba2VerificationStatus, BA2_GNRL_ENTRY_SIZE, BA2_HEADER_SIZE, BA2_MAGIC,
};
use crate::error::{
    MalformedArchiveKind, ResourceError, ResourceErrorKind, UnsupportedFeatureKind,
};
use crate::provider::VerifiedByteRange;
use crate::types::{PathPolicyVersion, ResourceLimits, ResourcePath};
use crate::zlib::inflate_bounded_from_source;

pub struct Ba2Archive {
    archive_name: String,
    header: Ba2ArchiveHeader,
    verification_status: Ba2VerificationStatus,
    path_policy: PathPolicyVersion,
    source: Box<dyn ByteSource>,
    entries: Vec<Ba2EntryMeta>,
    canonical_name_arena: Vec<u8>,
    raw_name_arena: Vec<u8>,
    sorted_entry_indices: Vec<u32>,
    invalidated: bool,
}

impl fmt::Debug for Ba2Archive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ba2Archive")
            .field("archive_name", &self.archive_name)
            .field("header", &self.header)
            .field("verification_status", &self.verification_status)
            .field("entry_count", &self.entries.len())
            .finish()
    }
}

impl Ba2Archive {
    pub fn open(
        archive_name: impl Into<String>,
        source: Box<dyn ByteSource>,
        path_policy: PathPolicyVersion,
        support_policy: Ba2SupportPolicy,
        limits: &ResourceLimits,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, ResourceError> {
        let archive_name = archive_name.into();
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(ResourceError::from(SourceError::Cancelled {
                offset: 0,
                bytes_read: 0,
            }));
        }
        source.ensure_open()?;
        source.validate_handle()?;
        source.validate_path_target()?;

        let source_len = source.len();
        if source_len < BA2_HEADER_SIZE {
            return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                archive_name,
                offset: 0,
                kind: MalformedArchiveKind::TruncatedHeader {
                    actual_len: source_len,
                },
            }));
        }

        let window_cap = limits
            .index_window_bytes
            .max(BA2_GNRL_ENTRY_SIZE as usize)
            .max(limits.max_path_bytes.saturating_add(2));
        let budget = WindowBudget::new(window_cap, window_cap as u64);
        let mut window = ReadWindow::new(window_cap as u64, &budget)?;

        let hdr_bytes = window.load_exact(source.as_ref(), 0, BA2_HEADER_SIZE, cancel)?;
        let magic = [hdr_bytes[0], hdr_bytes[1], hdr_bytes[2], hdr_bytes[3]];
        if magic != BA2_MAGIC {
            return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                archive_name,
                offset: 0,
                kind: MalformedArchiveKind::InvalidMagic { found: magic },
            }));
        }

        let raw_version = read_u32_le(hdr_bytes, 4);
        let version = support_policy.accepts_version(raw_version).ok_or_else(|| {
            ResourceError::new(ResourceErrorKind::UnsupportedArchiveVersion {
                archive_name: archive_name.clone(),
                version: raw_version,
            })
        })?;

        let format_tag = [hdr_bytes[8], hdr_bytes[9], hdr_bytes[10], hdr_bytes[11]];
        let format = if format_tag == *b"GNRL" {
            Ba2FormatType::General
        } else {
            return Err(ResourceError::new(
                ResourceErrorKind::UnsupportedArchiveVariant {
                    archive_name,
                    format_tag,
                },
            ));
        };

        let file_count = read_u32_le(hdr_bytes, 12);
        let name_table_offset = read_u64_le(hdr_bytes, 16);

        if file_count > limits.max_archive_entries {
            return Err(ResourceError::new(
                ResourceErrorKind::ArchiveLimitExceeded {
                    archive_name,
                    entries: file_count,
                    max_entries: limits.max_archive_entries,
                },
            ));
        }

        let entry_table_bytes = u64::from(file_count)
            .checked_mul(BA2_GNRL_ENTRY_SIZE)
            .ok_or_else(|| {
                ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name: archive_name.clone(),
                    offset: BA2_HEADER_SIZE,
                    kind: MalformedArchiveKind::EntryTableOverflow { file_count },
                })
            })?;
        let entry_table_end = BA2_HEADER_SIZE
            .checked_add(entry_table_bytes)
            .ok_or_else(|| {
                ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name: archive_name.clone(),
                    offset: BA2_HEADER_SIZE,
                    kind: MalformedArchiveKind::EntryTableOverflow { file_count },
                })
            })?;

        if entry_table_end > source_len {
            return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                archive_name,
                offset: BA2_HEADER_SIZE,
                kind: MalformedArchiveKind::EntryTableOutOfBounds {
                    required_end: entry_table_end,
                    source_len,
                },
            }));
        }

        if file_count > 0 {
            if name_table_offset == 0 {
                return Err(ResourceError::new(
                    ResourceErrorKind::UnsupportedArchiveFeature {
                        archive_name,
                        feature: UnsupportedFeatureKind::MissingNameTable,
                    },
                ));
            }
            if name_table_offset < entry_table_end {
                return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name,
                    offset: 16,
                    kind: MalformedArchiveKind::NameTableOverlapsEntryTable {
                        name_table_offset,
                        entry_table_end,
                    },
                }));
            }
            if name_table_offset >= source_len {
                return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name,
                    offset: 16,
                    kind: MalformedArchiveKind::NameTableOutOfBounds {
                        offset: name_table_offset,
                        source_len,
                    },
                }));
            }
        } else if name_table_offset != 0
            && (name_table_offset < entry_table_end || name_table_offset > source_len)
        {
            return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                archive_name,
                offset: 16,
                kind: MalformedArchiveKind::NameTableOutOfBounds {
                    offset: name_table_offset,
                    source_len,
                },
            }));
        }

        let count_usize = usize::try_from(file_count).map_err(|_| {
            ResourceError::from(SourceError::SizeConversionOverflow {
                value: u64::from(file_count),
            })
        })?;
        let mut entries = Vec::new();
        entries.try_reserve_exact(count_usize).map_err(|_| {
            ResourceError::new(ResourceErrorKind::AllocationFailed {
                requested: count_usize.saturating_mul(std::mem::size_of::<Ba2EntryMeta>()),
            })
        })?;

        let mut cursor = BA2_HEADER_SIZE;
        for entry_index in 0..file_count {
            let rec = window.load_exact(source.as_ref(), cursor, BA2_GNRL_ENTRY_SIZE, cancel)?;
            let name_hash = read_u32_le(rec, 0);
            let ext = [rec[4], rec[5], rec[6], rec[7]];
            let dir_hash = read_u32_le(rec, 8);
            let flags = read_u32_le(rec, 12);
            let data_offset = read_u64_le(rec, 16);
            let packed_size = read_u32_le(rec, 24);
            let unpacked_size = read_u32_le(rec, 28);
            let sentinel = read_u32_le(rec, 32);

            entries.push(Ba2EntryMeta {
                entry_index,
                name_hash,
                ext,
                dir_hash,
                flags,
                data_offset,
                packed_size,
                unpacked_size,
                sentinel,
                canonical_name_offset: 0,
                canonical_name_len: 0,
                raw_name_offset: 0,
                raw_name_len: 0,
            });
            cursor = cursor.checked_add(BA2_GNRL_ENTRY_SIZE).ok_or_else(|| {
                ResourceError::from(SourceError::OffsetOverflow {
                    offset: cursor,
                    len: BA2_GNRL_ENTRY_SIZE,
                })
            })?;
        }

        let mut canonical_name_arena = Vec::new();
        let mut raw_name_arena = Vec::new();
        let mut name_cursor = name_table_offset;

        if file_count > 0 {
            for entry in &mut entries {
                let len_end = name_cursor.checked_add(2).ok_or_else(|| {
                    ResourceError::new(ResourceErrorKind::MalformedArchive {
                        archive_name: archive_name.clone(),
                        offset: name_cursor,
                        kind: MalformedArchiveKind::TruncatedNameTable {
                            entry_index: entry.entry_index,
                            offset: name_cursor,
                        },
                    })
                })?;
                if len_end > source_len {
                    return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                        archive_name,
                        offset: name_cursor,
                        kind: MalformedArchiveKind::TruncatedNameTable {
                            entry_index: entry.entry_index,
                            offset: name_cursor,
                        },
                    }));
                }

                let len_bytes = window.load_exact(source.as_ref(), name_cursor, 2, cancel)?;
                let str_len = u16::from_le_bytes([len_bytes[0], len_bytes[1]]);
                name_cursor = len_end;

                let str_len_usize = usize::from(str_len);
                if str_len_usize > limits.max_path_bytes {
                    return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                        archive_name,
                        offset: name_cursor,
                        kind: MalformedArchiveKind::InvalidEntryPath {
                            entry_index: entry.entry_index,
                            error: crate::error::PathError::PathTooLong {
                                len: str_len_usize,
                                max_len: limits.max_path_bytes,
                            },
                        },
                    }));
                }

                let str_end = name_cursor.checked_add(u64::from(str_len)).ok_or_else(|| {
                    ResourceError::new(ResourceErrorKind::MalformedArchive {
                        archive_name: archive_name.clone(),
                        offset: name_cursor,
                        kind: MalformedArchiveKind::TruncatedNameTable {
                            entry_index: entry.entry_index,
                            offset: name_cursor,
                        },
                    })
                })?;
                if str_end > source_len {
                    return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                        archive_name,
                        offset: name_cursor,
                        kind: MalformedArchiveKind::TruncatedNameTable {
                            entry_index: entry.entry_index,
                            offset: name_cursor,
                        },
                    }));
                }

                let raw_path_bytes =
                    window.load_exact(source.as_ref(), name_cursor, u64::from(str_len), cancel)?;
                let parsed_path = ResourcePath::parse_bytes_with_limit(
                    raw_path_bytes,
                    path_policy,
                    limits.max_path_bytes,
                )
                .map_err(|error| {
                    ResourceError::new(ResourceErrorKind::MalformedArchive {
                        archive_name: archive_name.clone(),
                        offset: name_cursor,
                        kind: MalformedArchiveKind::InvalidEntryPath {
                            entry_index: entry.entry_index,
                            error,
                        },
                    })
                })?;

                let canonical_off = u32::try_from(canonical_name_arena.len()).map_err(|_| {
                    ResourceError::new(ResourceErrorKind::BudgetExceeded {
                        requested: canonical_name_arena.len() as u64,
                        limit: u64::from(u32::MAX),
                    })
                })?;
                let raw_off = u32::try_from(raw_name_arena.len()).map_err(|_| {
                    ResourceError::new(ResourceErrorKind::BudgetExceeded {
                        requested: raw_name_arena.len() as u64,
                        limit: u64::from(u32::MAX),
                    })
                })?;

                let canon_bytes = parsed_path.canonical().as_bytes();
                let raw_bytes = parsed_path.raw().as_bytes();
                canonical_name_arena
                    .try_reserve(canon_bytes.len())
                    .map_err(|_| {
                        ResourceError::new(ResourceErrorKind::AllocationFailed {
                            requested: canon_bytes.len(),
                        })
                    })?;
                canonical_name_arena.extend_from_slice(canon_bytes);
                raw_name_arena.try_reserve(raw_bytes.len()).map_err(|_| {
                    ResourceError::new(ResourceErrorKind::AllocationFailed {
                        requested: raw_bytes.len(),
                    })
                })?;
                raw_name_arena.extend_from_slice(raw_bytes);

                entry.canonical_name_offset = canonical_off;
                entry.canonical_name_len = str_len;
                entry.raw_name_offset = raw_off;
                entry.raw_name_len = str_len;
                name_cursor = str_end;
            }
        }

        let name_table_end = name_cursor;

        for entry in &entries {
            let stored_len = entry.stored_len();
            if stored_len == 0 {
                if entry.data_offset > source_len {
                    return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                        archive_name,
                        offset: entry.data_offset,
                        kind: MalformedArchiveKind::EntryDataOutOfBounds {
                            entry_index: entry.entry_index,
                            data_end: entry.data_offset,
                            source_len,
                        },
                    }));
                }
                continue;
            }

            if entry.data_offset < entry_table_end {
                return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name,
                    offset: entry.data_offset,
                    kind: MalformedArchiveKind::EntryDataInsideEntryTable {
                        entry_index: entry.entry_index,
                        data_offset: entry.data_offset,
                        entry_table_end,
                    },
                }));
            }

            let data_end = entry.data_offset.checked_add(stored_len).ok_or_else(|| {
                ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name: archive_name.clone(),
                    offset: entry.data_offset,
                    kind: MalformedArchiveKind::EntryDataOverflow {
                        entry_index: entry.entry_index,
                        data_offset: entry.data_offset,
                        stored_len,
                    },
                })
            })?;

            if data_end > source_len {
                return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name,
                    offset: entry.data_offset,
                    kind: MalformedArchiveKind::EntryDataOutOfBounds {
                        entry_index: entry.entry_index,
                        data_end,
                        source_len,
                    },
                }));
            }

            if file_count > 0
                && name_table_end > name_table_offset
                && entry.data_offset < name_table_end
                && data_end > name_table_offset
            {
                return Err(ResourceError::new(ResourceErrorKind::MalformedArchive {
                    archive_name,
                    offset: entry.data_offset,
                    kind: MalformedArchiveKind::EntryDataOverlapsNameTable {
                        entry_index: entry.entry_index,
                        data_offset: entry.data_offset,
                        data_end,
                        name_table_offset,
                        name_table_end,
                    },
                }));
            }
        }

        source.validate_handle()?;
        source.validate_path_target()?;

        let mut sorted_entry_indices = Vec::new();
        sorted_entry_indices
            .try_reserve_exact(count_usize)
            .map_err(|_| {
                ResourceError::new(ResourceErrorKind::AllocationFailed {
                    requested: count_usize.saturating_mul(std::mem::size_of::<u32>()),
                })
            })?;
        for idx in 0..file_count {
            sorted_entry_indices.push(idx);
        }

        sorted_entry_indices.sort_by(|&a, &b| {
            let ea = &entries[a as usize];
            let eb = &entries[b as usize];
            let sa = slice_arena(
                &canonical_name_arena,
                ea.canonical_name_offset,
                ea.canonical_name_len,
            );
            let sb = slice_arena(
                &canonical_name_arena,
                eb.canonical_name_offset,
                eb.canonical_name_len,
            );
            sa.cmp(sb).then_with(|| a.cmp(&b))
        });

        Ok(Self {
            archive_name,
            header: Ba2ArchiveHeader {
                version,
                format,
                file_count,
                name_table_offset,
            },
            verification_status: Ba2VerificationStatus::UnverifiedAgainstRealLocalSamples,
            path_policy,
            source,
            entries,
            canonical_name_arena,
            raw_name_arena,
            sorted_entry_indices,
            invalidated: false,
        })
    }

    pub const fn is_invalidated(&self) -> bool {
        self.invalidated
    }

    pub fn invalidate_index(&mut self) {
        self.invalidated = true;
        self.entries.clear();
        self.canonical_name_arena.clear();
        self.raw_name_arena.clear();
        self.sorted_entry_indices.clear();
    }

    pub fn archive_name(&self) -> &str {
        &self.archive_name
    }

    pub const fn header(&self) -> Ba2ArchiveHeader {
        self.header
    }

    pub const fn verification_status(&self) -> Ba2VerificationStatus {
        self.verification_status
    }

    pub const fn path_policy(&self) -> PathPolicyVersion {
        self.path_policy
    }

    pub fn source_identity(&self) -> &SourceIdentity {
        self.source.identity()
    }

    pub fn guarantee(&self) -> ImmutabilityGuarantee {
        self.source.guarantee()
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    pub fn info(&self) -> Ba2ArchiveInfo {
        Ba2ArchiveInfo {
            archive_name: self.archive_name.clone(),
            header: self.header,
            verification_status: self.verification_status,
            path_policy: self.path_policy,
            entry_count: self.header.file_count,
            source_identity: self.source.identity().clone(),
        }
    }

    pub fn entry_meta(&self, entry_index: u32) -> Option<&Ba2EntryMeta> {
        self.entries.get(entry_index as usize)
    }

    pub fn entry_canonical_name(&self, entry: &Ba2EntryMeta) -> &str {
        let bytes = slice_arena(
            &self.canonical_name_arena,
            entry.canonical_name_offset,
            entry.canonical_name_len,
        );
        std::str::from_utf8(bytes).unwrap_or("")
    }

    pub fn entry_raw_name(&self, entry: &Ba2EntryMeta) -> &str {
        let bytes = slice_arena(
            &self.raw_name_arena,
            entry.raw_name_offset,
            entry.raw_name_len,
        );
        std::str::from_utf8(bytes).unwrap_or("")
    }

    pub fn find_matching_entries_slice(
        &self,
        path: &ResourcePath,
    ) -> Result<&[u32], ResourceError> {
        if self.invalidated {
            return Err(ResourceError::new(
                ResourceErrorKind::ArchiveIndexInvalidated {
                    archive_name: self.archive_name.clone(),
                },
            ));
        }
        if path.policy() != self.path_policy {
            return Err(ResourceError::new(ResourceErrorKind::PathPolicyMismatch {
                expected: self.path_policy,
                actual: path.policy(),
            }));
        }
        let needle = path.canonical().as_bytes();
        let start = self.sorted_entry_indices.partition_point(|&idx| {
            let entry = &self.entries[idx as usize];
            let name = slice_arena(
                &self.canonical_name_arena,
                entry.canonical_name_offset,
                entry.canonical_name_len,
            );
            name.cmp(needle) == Ordering::Less
        });
        let end = self.sorted_entry_indices[start..]
            .iter()
            .take_while(|&&idx| {
                let entry = &self.entries[idx as usize];
                slice_arena(
                    &self.canonical_name_arena,
                    entry.canonical_name_offset,
                    entry.canonical_name_len,
                ) == needle
            })
            .count()
            + start;
        Ok(&self.sorted_entry_indices[start..end])
    }

    pub fn find_matching_entries(&self, path: &ResourcePath) -> Vec<u32> {
        self.find_matching_entries_slice(path)
            .map(|s| s.to_vec())
            .unwrap_or_default()
    }

    pub fn verified_range_for_entry(&self, entry_index: u32) -> Option<VerifiedByteRange> {
        if self.invalidated {
            return None;
        }
        let entry = self.entries.get(entry_index as usize)?;
        let id = self.source.identity();
        Some(VerifiedByteRange {
            source_generation: id.generation(),
            source_instance_id: id.instance_id(),
            offset: entry.data_offset,
            stored_len: entry.stored_len(),
            logical_len: entry.logical_len(),
            compression: entry.compression(),
            immutability: self.source.guarantee(),
        })
    }

    pub fn validate_freshness(&self, strict_publication: bool) -> Result<(), ResourceError> {
        if self.invalidated {
            return Err(ResourceError::new(
                ResourceErrorKind::ArchiveIndexInvalidated {
                    archive_name: self.archive_name.clone(),
                },
            ));
        }
        self.source.ensure_open()?;
        if strict_publication {
            let _ = validate_for_publication(self.source.as_ref())?;
        } else {
            self.source.validate_handle()?;
            self.source.validate_path_target()?;
        }
        Ok(())
    }

    pub fn read_entry_payload(
        &self,
        entry_index: u32,
        limits: &ResourceLimits,
        cancel: Option<&CancelToken>,
        strict_publication: bool,
    ) -> Result<Vec<u8>, ResourceError> {
        if self.invalidated {
            return Err(ResourceError::new(
                ResourceErrorKind::ArchiveIndexInvalidated {
                    archive_name: self.archive_name.clone(),
                },
            ));
        }
        let entry = self
            .entries
            .get(entry_index as usize)
            .ok_or_else(|| ResourceError::new(ResourceErrorKind::RangeMismatch))?;

        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(ResourceError::from(SourceError::Cancelled {
                offset: entry.data_offset,
                bytes_read: 0,
            }));
        }

        self.validate_freshness(strict_publication)?;

        let logical_len = entry.logical_len();
        if logical_len > limits.max_read_bytes {
            return Err(ResourceError::new(ResourceErrorKind::BudgetExceeded {
                requested: logical_len,
                limit: limits.max_read_bytes,
            }));
        }

        let payload = if entry.packed_size == 0 {
            let out_len = usize::try_from(logical_len).map_err(|_| {
                ResourceError::from(SourceError::SizeConversionOverflow { value: logical_len })
            })?;
            let mut buf = Vec::new();
            buf.try_reserve_exact(out_len).map_err(|_| {
                ResourceError::new(ResourceErrorKind::AllocationFailed { requested: out_len })
            })?;
            buf.resize(out_len, 0);
            if out_len > 0 {
                read_exact_at(self.source.as_ref(), entry.data_offset, &mut buf, cancel)?;
            }
            buf
        } else {
            inflate_bounded_from_source(
                self.source.as_ref(),
                &self.archive_name,
                entry.entry_index,
                entry.data_offset,
                u64::from(entry.packed_size),
                logical_len,
                limits.max_read_bytes,
                cancel,
            )?
        };

        self.validate_freshness(strict_publication)?;
        Ok(payload)
    }
}

fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_u64_le(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}

fn slice_arena(arena: &[u8], offset: u32, len: u16) -> &[u8] {
    let start = offset as usize;
    let end = start.saturating_add(usize::from(len));
    &arena[start..end]
}
