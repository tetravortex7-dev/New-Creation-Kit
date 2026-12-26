#![allow(dead_code)]

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ck_format::{
    walk_plugin, FourCc, Limits, RecordEvent, SubrecordPolicy, WalkEvent, RECORD_FLAG_COMPRESSED,
};
use ck_io::{
    ByteSource, CancelToken, ImmutabilityGuarantee, SourceError, SourceGeneration, SourceIdentity,
    StaleReason, UnprovenReason,
};
use flate2::write::ZlibEncoder;
use flate2::Compression;

pub fn make_subrecord(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if data.len() > u16::MAX as usize {
        out.extend_from_slice(b"XXXX");
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(data);
    } else {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(data.len() as u16).to_le_bytes());
        out.extend_from_slice(data);
    }
    out
}

pub fn make_record(
    tag: &[u8; 4],
    flags: u32,
    form_id: u32,
    timestamp: u16,
    vc: u16,
    internal_ver: u16,
    unknown: u16,
    payload: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + payload.len());
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&form_id.to_le_bytes());
    out.extend_from_slice(&timestamp.to_le_bytes());
    out.extend_from_slice(&vc.to_le_bytes());
    out.extend_from_slice(&internal_ver.to_le_bytes());
    out.extend_from_slice(&unknown.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn make_tes4(num_records: u32) -> Vec<u8> {
    let mut hedr = Vec::with_capacity(12);
    hedr.extend_from_slice(&1.0f32.to_bits().to_le_bytes());
    hedr.extend_from_slice(&num_records.to_le_bytes());
    hedr.extend_from_slice(&0x0000_0800u32.to_le_bytes());
    let payload = make_subrecord(b"HEDR", &hedr);
    make_record(b"TES4", 0, 0, 0x1234, 0x5678, 131, 0, &payload)
}

pub fn make_group(label: [u8; 4], group_type: i32, children: &[u8]) -> Vec<u8> {
    let total = (24 + children.len()) as u32;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(b"GRUP");
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&label);
    out.extend_from_slice(&group_type.to_le_bytes());
    out.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    out.extend_from_slice(children);
    out
}

pub fn zlib_compress_level(raw: &[u8], level: Compression) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), level);
    enc.write_all(raw).unwrap();
    enc.finish().unwrap()
}

pub fn make_compressed_payload_raw(declared_len: u32, stream: &[u8]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(4 + stream.len());
    payload.extend_from_slice(&declared_len.to_le_bytes());
    payload.extend_from_slice(stream);
    payload
}

pub fn make_compressed_record(
    tag: &[u8; 4],
    form_id: u32,
    raw_body: &[u8],
    level: Compression,
) -> Vec<u8> {
    let stream = zlib_compress_level(raw_body, level);
    let payload = make_compressed_payload_raw(raw_body.len() as u32, &stream);
    make_record(
        tag,
        RECORD_FLAG_COMPRESSED,
        form_id,
        0x2211,
        0x4433,
        131,
        0x0007,
        &payload,
    )
}

pub fn make_compressed_record_with_stream(
    tag: &[u8; 4],
    form_id: u32,
    declared_len: u32,
    stream: &[u8],
) -> Vec<u8> {
    let payload = make_compressed_payload_raw(declared_len, stream);
    make_record(
        tag,
        RECORD_FLAG_COMPRESSED,
        form_id,
        0x1100,
        0x2200,
        131,
        0,
        &payload,
    )
}

pub fn wrap_records_in_plugin(records: &[Vec<u8>]) -> Vec<u8> {
    let mut group_body = Vec::new();
    for rec in records {
        group_body.extend_from_slice(rec);
    }
    let grp = make_group(*b"MISC", 0, &group_body);
    let mut plugin = make_tes4(records.len() as u32);
    plugin.extend_from_slice(&grp);
    plugin
}

pub fn extract_records(plugin: &[u8]) -> Vec<RecordEvent> {
    let mut out = Vec::new();
    walk_plugin(
        plugin,
        Limits::load_lab_default(),
        SubrecordPolicy::AllowOpaque,
        |ev| {
            if let WalkEvent::Record(rec) = ev {
                out.push(rec.clone());
            }
            Ok(())
        },
    )
    .unwrap();
    out
}

pub fn make_sample_subrecord_body(label: &str, extra_bytes: usize) -> Vec<u8> {
    let mut body = Vec::new();
    let mut edid = label.as_bytes().to_vec();
    edid.push(0);
    body.extend_from_slice(&make_subrecord(b"EDID", &edid));
    let mut data = Vec::with_capacity(extra_bytes);
    for i in 0..extra_bytes {
        data.push(((i * 31 + 17) & 0xFF) as u8);
    }
    body.extend_from_slice(&make_subrecord(b"DATA", &data));
    body
}

pub struct ControlledSource {
    bytes: Mutex<Vec<u8>>,
    identity: SourceIdentity,
    guarantee: ImmutabilityGuarantee,
    max_chunk_per_read: usize,
    stale_after_reads: Option<usize>,
    read_calls: AtomicUsize,
    cancel_after_reads: Option<(usize, CancelToken)>,
    marked_stale: AtomicBool,
}

impl ControlledSource {
    pub fn new_strong(bytes: Vec<u8>, generation: u64, max_chunk_per_read: usize) -> Self {
        let len = bytes.len() as u64;
        Self {
            bytes: Mutex::new(bytes),
            identity: SourceIdentity::custom(SourceGeneration::new(generation), len),
            guarantee: ImmutabilityGuarantee::OwnedImmutableMemory,
            max_chunk_per_read: max_chunk_per_read.max(1),
            stale_after_reads: None,
            read_calls: AtomicUsize::new(0),
            cancel_after_reads: None,
            marked_stale: AtomicBool::new(false),
        }
    }

    pub fn new_unproven(bytes: Vec<u8>, generation: u64) -> Self {
        let len = bytes.len() as u64;
        Self {
            bytes: Mutex::new(bytes),
            identity: SourceIdentity::custom(SourceGeneration::new(generation), len),
            guarantee: ImmutabilityGuarantee::MetadataOnlyUnproven {
                reason: UnprovenReason::SyntheticOrCustomBackend,
            },
            max_chunk_per_read: 64,
            stale_after_reads: None,
            read_calls: AtomicUsize::new(0),
            cancel_after_reads: None,
            marked_stale: AtomicBool::new(false),
        }
    }

    pub fn with_cancel_after_reads(mut self, reads: usize, token: CancelToken) -> Self {
        self.cancel_after_reads = Some((reads, token));
        self
    }

    pub fn with_stale_after_reads(mut self, reads: usize) -> Self {
        self.stale_after_reads = Some(reads);
        self
    }

    pub fn trigger_stale(&self) {
        self.marked_stale.store(true, Ordering::Release);
    }

    pub fn overwrite_byte_in_place(&self, offset: usize, value: u8) {
        let mut guard = self.bytes.lock().unwrap();
        guard[offset] = value;
    }

    pub fn read_calls(&self) -> usize {
        self.read_calls.load(Ordering::Acquire)
    }
}

impl ByteSource for ControlledSource {
    fn len(&self) -> u64 {
        self.identity.byte_len()
    }

    fn identity(&self) -> &SourceIdentity {
        &self.identity
    }

    fn guarantee(&self) -> ImmutabilityGuarantee {
        self.guarantee
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        let call_num = self.read_calls.fetch_add(1, Ordering::AcqRel) + 1;
        if let Some((limit, ref token)) = self.cancel_after_reads {
            if call_num >= limit {
                token.cancel();
            }
        }
        if let Some(limit) = self.stale_after_reads {
            if call_num >= limit {
                self.marked_stale.store(true, Ordering::Release);
            }
        }
        let guard = self.bytes.lock().unwrap();
        let start = usize::try_from(offset).unwrap();
        if start >= guard.len() || dst.is_empty() {
            return Ok(0);
        }
        let avail = guard.len() - start;
        let to_copy = avail.min(dst.len()).min(self.max_chunk_per_read);
        dst[..to_copy].copy_from_slice(&guard[start..start + to_copy]);
        Ok(to_copy)
    }

    fn validate_handle(&self) -> Result<(), SourceError> {
        if self.marked_stale.load(Ordering::Acquire) {
            return Err(SourceError::StaleSource {
                reason: StaleReason::Truncated {
                    recorded_len: self.identity.byte_len(),
                    actual_len: self.identity.byte_len().saturating_sub(1),
                },
                generation: self.identity.generation(),
            });
        }
        Ok(())
    }

    fn validate_path_target(&self) -> Result<(), SourceError> {
        self.validate_handle()
    }
}

pub fn tag_from(bytes: &[u8; 4]) -> FourCc {
    FourCc(*bytes)
}

pub fn temp_file_path(name: &str) -> std::path::PathBuf {
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("ck_decode_{}_{}_{}.esp", name, pid, nanos))
}

pub struct TempFileGuard {
    pub path: std::path::PathBuf,
    _keep: Arc<()>,
}

impl TempFileGuard {
    pub fn write(name: &str, data: &[u8]) -> Self {
        let path = temp_file_path(name);
        std::fs::write(&path, data).unwrap();
        Self {
            path,
            _keep: Arc::new(()),
        }
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
