#![allow(dead_code)]

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use ck_format::{
    GroupHeader, HedrFields, RecordHeader, FOURCC_DATA, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4,
    FOURCC_XXXX, RECORD_FLAG_COMPRESSED,
};
use ck_io::{
    ByteSource, CancelToken, ImmutabilityGuarantee, SourceError, SourceGeneration, SourceIdentity,
    StaleReason, UnprovenReason,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

pub struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    pub fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ck_io_test_{}_{}_{}", label, pid, id));
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    pub fn file_path(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    pub fn write_file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.file_path(name);
        let mut f = File::create(&path).expect("create temp fixture");
        f.write_all(bytes).expect("write temp fixture");
        f.sync_all().expect("sync temp fixture");
        path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub struct MockByteSource {
    data: Vec<u8>,
    reported_len: u64,
    identity: SourceIdentity,
    guarantee: ImmutabilityGuarantee,
    max_chunk: usize,
    interrupt_every: Option<u64>,
    always_interrupt: bool,
    premature_eof_at: Option<u64>,
    protocol_excess: bool,
    cancel_on_call: Option<(u64, CancelToken)>,
    stale_handle: Arc<AtomicBool>,
    stale_path: Arc<AtomicBool>,
    calls: Arc<AtomicU64>,
    validate_handle_calls: Arc<AtomicU64>,
    validate_path_calls: Arc<AtomicU64>,
}

impl MockByteSource {
    pub fn new(data: Vec<u8>, generation: SourceGeneration) -> Self {
        let len = data.len() as u64;
        Self {
            data,
            reported_len: len,
            identity: SourceIdentity::custom(generation, len),
            guarantee: ImmutabilityGuarantee::MetadataOnlyUnproven {
                reason: UnprovenReason::SyntheticOrCustomBackend,
            },
            max_chunk: usize::MAX,
            interrupt_every: None,
            always_interrupt: false,
            premature_eof_at: None,
            protocol_excess: false,
            cancel_on_call: None,
            stale_handle: Arc::new(AtomicBool::new(false)),
            stale_path: Arc::new(AtomicBool::new(false)),
            calls: Arc::new(AtomicU64::new(0)),
            validate_handle_calls: Arc::new(AtomicU64::new(0)),
            validate_path_calls: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn with_max_chunk(mut self, max_chunk: usize) -> Self {
        self.max_chunk = max_chunk.max(1);
        self
    }

    pub fn with_interrupt_every(mut self, every: u64) -> Self {
        self.interrupt_every = Some(every.max(1));
        self
    }

    pub fn with_always_interrupt(mut self) -> Self {
        self.always_interrupt = true;
        self
    }

    pub fn with_premature_eof_at(mut self, limit: u64) -> Self {
        self.premature_eof_at = Some(limit);
        self
    }

    pub fn with_protocol_excess(mut self) -> Self {
        self.protocol_excess = true;
        self
    }

    pub fn with_cancel_on_call(mut self, call_index: u64, token: CancelToken) -> Self {
        self.cancel_on_call = Some((call_index, token));
        self
    }

    pub fn with_guarantee(mut self, guarantee: ImmutabilityGuarantee) -> Self {
        self.guarantee = guarantee;
        self
    }

    pub fn stale_handle_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stale_handle)
    }

    pub fn stale_path_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stale_path)
    }

    pub fn call_count(&self) -> u64 {
        self.calls.load(Ordering::Acquire)
    }

    pub fn validate_handle_calls(&self) -> u64 {
        self.validate_handle_calls.load(Ordering::Acquire)
    }

    pub fn validate_path_calls(&self) -> u64 {
        self.validate_path_calls.load(Ordering::Acquire)
    }
}

impl ByteSource for MockByteSource {
    fn len(&self) -> u64 {
        self.reported_len
    }

    fn identity(&self) -> &SourceIdentity {
        &self.identity
    }

    fn guarantee(&self) -> ImmutabilityGuarantee {
        self.guarantee
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        let call_num = self.calls.fetch_add(1, Ordering::AcqRel) + 1;
        if let Some((trigger, ref token)) = self.cancel_on_call {
            if call_num == trigger {
                token.cancel();
            }
        }
        if self.always_interrupt {
            return Err(SourceError::Interrupted { offset });
        }
        if let Some(every) = self.interrupt_every {
            if call_num % every == 0 {
                return Err(SourceError::Interrupted { offset });
            }
        }
        if self.protocol_excess {
            return Ok(dst.len().saturating_add(1));
        }

        let effective_len = match self.premature_eof_at {
            Some(limit) => limit.min(self.data.len() as u64),
            None => self.data.len() as u64,
        };
        if offset >= effective_len || dst.is_empty() {
            return Ok(0);
        }
        let start = offset as usize;
        let available = (effective_len - offset) as usize;
        let to_copy = available.min(dst.len()).min(self.max_chunk);
        dst[..to_copy].copy_from_slice(&self.data[start..start + to_copy]);
        Ok(to_copy)
    }

    fn validate_handle(&self) -> Result<(), SourceError> {
        self.validate_handle_calls.fetch_add(1, Ordering::AcqRel);
        if self.stale_handle.load(Ordering::Acquire) {
            return Err(SourceError::StaleSource {
                reason: StaleReason::Truncated {
                    recorded_len: self.reported_len,
                    actual_len: self.reported_len / 2,
                },
                generation: self.identity.generation(),
            });
        }
        Ok(())
    }

    fn validate_path_target(&self) -> Result<(), SourceError> {
        self.validate_path_calls.fetch_add(1, Ordering::AcqRel);
        if self.stale_path.load(Ordering::Acquire) {
            return Err(SourceError::StaleSource {
                reason: StaleReason::PathTargetReplaced,
                generation: self.identity.generation(),
            });
        }
        Ok(())
    }
}

pub fn append_subrecord(buf: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    let len = u16::try_from(data.len()).expect("short subrecord len");
    buf.extend_from_slice(&tag);
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(data);
}

pub fn append_xxxx_subrecord(buf: &mut Vec<u8>, tag: [u8; 4], raw_short_len: u16, data: &[u8]) {
    let ext_len = u32::try_from(data.len()).expect("u32 len");
    buf.extend_from_slice(&FOURCC_XXXX.0);
    buf.extend_from_slice(&4u16.to_le_bytes());
    buf.extend_from_slice(&ext_len.to_le_bytes());
    buf.extend_from_slice(&tag);
    buf.extend_from_slice(&raw_short_len.to_le_bytes());
    buf.extend_from_slice(data);
}

pub fn make_record(mut header: RecordHeader, payload: &[u8]) -> Vec<u8> {
    header.data_size = u32::try_from(payload.len()).expect("payload u32");
    let mut out = Vec::with_capacity(24 + payload.len());
    header.write_to(&mut out);
    out.extend_from_slice(payload);
    out
}

pub fn make_compressed_record(
    mut header: RecordHeader,
    declared_uncompressed_size: u32,
    stream: &[u8],
) -> Vec<u8> {
    header.flags |= RECORD_FLAG_COMPRESSED;
    let mut payload = Vec::with_capacity(4 + stream.len());
    payload.extend_from_slice(&declared_uncompressed_size.to_le_bytes());
    payload.extend_from_slice(stream);
    make_record(header, &payload)
}

pub fn make_group(label: [u8; 4], group_type_raw: i32, tail: [u8; 8], children: &[u8]) -> Vec<u8> {
    let size = u32::try_from(24 + children.len()).expect("group u32");
    let hdr = GroupHeader {
        size,
        label,
        group_type_raw,
        tail,
    };
    let mut out = Vec::with_capacity(24 + children.len());
    hdr.write_to(&mut out);
    out.extend_from_slice(children);
    out
}

pub fn build_rich_plugin(include_large_xxxx: bool, include_opaque: bool) -> Vec<u8> {
    let mut tes4_payload = Vec::new();
    let hedr = HedrFields {
        version_bits: 1.0f32.to_bits(),
        num_records: 5,
        next_form_id: 0x0000_0810,
    };
    let mut hedr_bytes = Vec::with_capacity(12);
    hedr.write_to(&mut hedr_bytes);
    append_subrecord(&mut tes4_payload, FOURCC_HEDR.0, &hedr_bytes);
    append_subrecord(&mut tes4_payload, FOURCC_MAST.0, b"Fallout4.esm\0");
    append_subrecord(&mut tes4_payload, FOURCC_DATA.0, &0u64.to_le_bytes());
    append_subrecord(&mut tes4_payload, FOURCC_MAST.0, b"DLCRobot.esm\0");
    append_subrecord(&mut tes4_payload, FOURCC_DATA.0, &42u64.to_le_bytes());
    append_subrecord(&mut tes4_payload, *b"CNAM", b"AuthorName\0");

    let tes4 = make_record(
        RecordHeader {
            record_type: FOURCC_TES4,
            data_size: 0,
            flags: 0x0000_0281 | 0x0000_4000,
            form_id: 0,
            timestamp: 123,
            version_control_info: 456,
            internal_version: 131,
            unknown: 7,
        },
        &tes4_payload,
    );

    let empty_group = make_group(*b"KYWD", 0, [1, 2, 3, 4, 5, 6, 7, 8], &[]);

    let mut rec1_payload = Vec::new();
    append_subrecord(&mut rec1_payload, *b"EDID", b"TestLocation01\0");
    append_subrecord(&mut rec1_payload, *b"FULL", b"Sample Location\0");
    let rec1 = make_record(
        RecordHeader {
            record_type: ck_format::FourCc(*b"LCTN"),
            data_size: 0,
            flags: 0,
            form_id: 0x0100_0801,
            timestamp: 10,
            version_control_info: 20,
            internal_version: 131,
            unknown: 0,
        },
        &rec1_payload,
    );

    let zero_payload_rec = make_record(
        RecordHeader {
            record_type: ck_format::FourCc(*b"MISC"),
            data_size: 0,
            flags: 0x0000_1000,
            form_id: 0x0100_0802,
            timestamp: 11,
            version_control_info: 21,
            internal_version: 131,
            unknown: 3,
        },
        &[],
    );

    let compressed_rec = make_compressed_record(
        RecordHeader {
            record_type: ck_format::FourCc(*b"CELL"),
            data_size: 0,
            flags: 0,
            form_id: 0x0100_0803,
            timestamp: 12,
            version_control_info: 22,
            internal_version: 131,
            unknown: 4,
        },
        256,
        &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01, 0xDE, 0xAD],
    );

    let mut inner_children = Vec::new();
    inner_children.extend_from_slice(&rec1);
    inner_children.extend_from_slice(&zero_payload_rec);
    inner_children.extend_from_slice(&compressed_rec);

    if include_large_xxxx {
        let mut xxxx_payload = Vec::new();
        let big_blob: Vec<u8> = (0..70_000usize).map(|i| (i % 251) as u8).collect();
        append_xxxx_subrecord(&mut xxxx_payload, *b"DATA", 0, &big_blob);
        let big_rec = make_record(
            RecordHeader {
                record_type: ck_format::FourCc(*b"NAVM"),
                data_size: 0,
                flags: 0,
                form_id: 0x0100_0804,
                timestamp: 13,
                version_control_info: 23,
                internal_version: 131,
                unknown: 5,
            },
            &xxxx_payload,
        );
        inner_children.extend_from_slice(&big_rec);
    }

    if include_opaque {
        let opaque_rec = make_record(
            RecordHeader {
                record_type: ck_format::FourCc(*b"XOPQ"),
                data_size: 0,
                flags: 0x0000_8000,
                form_id: 0x0100_0805,
                timestamp: 14,
                version_control_info: 24,
                internal_version: 131,
                unknown: 6,
            },
            &[0xFF, 0x01, 0x02],
        );
        inner_children.extend_from_slice(&opaque_rec);
    }

    let nested_unknown_group = make_group([0x11, 0x22, 0x33, 0x44], 99, [9; 8], &inner_children);
    let top_group = make_group(*b"LCTN", 0, [0xAA; 8], &nested_unknown_group);

    let mut plugin = Vec::new();
    plugin.extend_from_slice(&tes4);
    plugin.extend_from_slice(&empty_group);
    plugin.extend_from_slice(&top_group);
    plugin
}
