#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use ck_io::{
    ByteSource, ImmutabilityGuarantee, MemorySource, SourceError, SourceGeneration, SourceIdentity,
};
use flate2::write::ZlibEncoder;
use flate2::Compression;

static TEMP_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

pub struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    pub fn new(prefix: &str) -> Self {
        let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ck_resources_{}_{}_{}", prefix, pid, seq));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write_file(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let mut full = self.path.clone();
        for part in rel.split(['\\', '/']) {
            assert!(!part.is_empty() && !part.contains(':'));
            let mut components = Path::new(part).components();
            assert!(matches!(
                components.next(),
                Some(std::path::Component::Normal(_))
            ));
            assert!(components.next().is_none());
            full.push(part);
        }
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&full, bytes).expect("write temp file");
        full
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub struct SyntheticBa2Entry<'a> {
    pub path: &'a str,
    pub payload: &'a [u8],
    pub compress: bool,
}

pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).expect("zlib write");
    encoder.finish().expect("zlib finish")
}

pub fn build_synthetic_ba2(
    version: u32,
    format_tag: [u8; 4],
    entries: &[SyntheticBa2Entry<'_>],
) -> Vec<u8> {
    let file_count = entries.len() as u32;
    let header_size: usize = 24;
    let entry_size: usize = 36;
    let entry_table_end = header_size + entries.len() * entry_size;

    let mut payloads: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.compress {
            let packed = zlib_compress(entry.payload);
            let packed_len = packed.len() as u32;
            let unpacked_len = entry.payload.len() as u32;
            payloads.push((packed, packed_len, unpacked_len));
        } else {
            payloads.push((entry.payload.to_vec(), 0, entry.payload.len() as u32));
        }
    }

    let mut data_offsets: Vec<u64> = Vec::with_capacity(entries.len());
    let mut cursor = entry_table_end as u64;
    for (bytes, _, _) in &payloads {
        data_offsets.push(cursor);
        cursor += bytes.len() as u64;
    }

    let name_table_offset = if entries.is_empty() { 0 } else { cursor };

    let mut out = Vec::new();
    out.extend_from_slice(b"BTDX");
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&format_tag);
    out.extend_from_slice(&file_count.to_le_bytes());
    out.extend_from_slice(&name_table_offset.to_le_bytes());

    for (idx, (entry, (_, packed_size, unpacked_size))) in
        entries.iter().zip(payloads.iter()).enumerate()
    {
        out.extend_from_slice(&(idx as u32 + 1).to_le_bytes());
        out.extend_from_slice(b"bin\0");
        out.extend_from_slice(&0x1234_5678u32.to_le_bytes());
        out.extend_from_slice(&0x0010_0100u32.to_le_bytes());
        out.extend_from_slice(&data_offsets[idx].to_le_bytes());
        out.extend_from_slice(&packed_size.to_le_bytes());
        out.extend_from_slice(&unpacked_size.to_le_bytes());
        out.extend_from_slice(&0xBAAD_F00Du32.to_le_bytes());
        let _ = entry;
    }

    for (bytes, _, _) in &payloads {
        out.extend_from_slice(bytes);
    }

    if !entries.is_empty() {
        for entry in entries {
            let name_bytes = entry.path.as_bytes();
            let len_u16 = name_bytes.len() as u16;
            out.extend_from_slice(&len_u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
        }
    }

    out
}

pub fn build_minimal_tes4(masters: &[&str], flags: u32) -> Vec<u8> {
    let mut subrecords = Vec::new();
    subrecords.extend_from_slice(b"HEDR");
    subrecords.extend_from_slice(&12u16.to_le_bytes());
    subrecords.extend_from_slice(&1.0f32.to_le_bytes());
    subrecords.extend_from_slice(&0u32.to_le_bytes());
    subrecords.extend_from_slice(&0x800u32.to_le_bytes());

    for master in masters {
        let mut name_bytes = master.as_bytes().to_vec();
        name_bytes.push(0);
        subrecords.extend_from_slice(b"MAST");
        subrecords.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        subrecords.extend_from_slice(&name_bytes);
        subrecords.extend_from_slice(b"DATA");
        subrecords.extend_from_slice(&8u16.to_le_bytes());
        subrecords.extend_from_slice(&0u64.to_le_bytes());
    }

    let mut out = Vec::with_capacity(24 + subrecords.len());
    out.extend_from_slice(b"TES4");
    out.extend_from_slice(&(subrecords.len() as u32).to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&subrecords);
    out
}

pub struct ShortReadInterruptSource {
    inner: MemorySource,
    max_chunk: usize,
    interrupt_every: usize,
    calls: AtomicUsize,
}

impl ShortReadInterruptSource {
    pub fn new(
        bytes: Vec<u8>,
        generation: SourceGeneration,
        max_chunk: usize,
        interrupt_every: usize,
    ) -> Self {
        Self {
            inner: MemorySource::from_vec(bytes, generation),
            max_chunk: max_chunk.max(1),
            interrupt_every,
            calls: AtomicUsize::new(0),
        }
    }
}

impl ByteSource for ShortReadInterruptSource {
    fn len(&self) -> u64 {
        self.inner.len()
    }

    fn identity(&self) -> &SourceIdentity {
        self.inner.identity()
    }

    fn guarantee(&self) -> ImmutabilityGuarantee {
        ImmutabilityGuarantee::OwnedImmutableMemory
    }

    fn read_some_at(&self, offset: u64, dst: &mut [u8]) -> Result<usize, SourceError> {
        let call_num = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        if self.interrupt_every > 0 && call_num % self.interrupt_every == 0 {
            return Err(SourceError::Interrupted { offset });
        }
        let capped = dst.len().min(self.max_chunk);
        self.inner.read_some_at(offset, &mut dst[..capped])
    }

    fn validate_handle(&self) -> Result<(), SourceError> {
        Ok(())
    }

    fn validate_path_target(&self) -> Result<(), SourceError> {
        Ok(())
    }
}
