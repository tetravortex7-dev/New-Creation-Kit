mod common;

use std::io::Read;

use ck_decode::{
    walk_and_decode_source, walk_and_decode_source_for_publication, DecodeErrorKind, DecodeLimits,
    RecordDecoder, VerifiedRecordEnvelope,
};
use ck_format::{Limits, SubrecordPolicy, RECORD_FLAG_COMPRESSED};
use ck_io::{FileSource, MemorySource, ReadWindow, SourceGeneration, WindowBudget};
use common::{
    extract_records, make_compressed_record_with_stream, make_group, make_record,
    make_sample_subrecord_body, make_tes4, wrap_records_in_plugin, zlib_compress_level,
    TempFileGuard,
};
use flate2::read::ZlibDecoder;
use flate2::{Compression, Crc};

#[derive(Debug, Clone, PartialEq, Eq)]
struct LabRecordDescriptor {
    seq_index: u64,
    file_offset: u64,
    payload_offset: u64,
    type4: u32,
    form_id: u32,
    flags: u32,
    payload_size: u32,
    declared_uncompressed_size: u32,
    is_compressed: bool,
}

struct LabStreamDigest {
    crc: Crc,
    fnv64: u64,
    record_count: u64,
    total_payload_bytes: u64,
}

impl LabStreamDigest {
    fn new() -> Self {
        Self {
            crc: Crc::new(),
            fnv64: 14695981039346656037u64,
            record_count: 0,
            total_payload_bytes: 0,
        }
    }

    fn update(&mut self, desc: &LabRecordDescriptor, payload: &[u8]) {
        let mut meta = [0u8; 24];
        meta[0..8].copy_from_slice(&desc.seq_index.to_le_bytes());
        meta[8..12].copy_from_slice(&desc.type4.to_le_bytes());
        meta[12..16].copy_from_slice(&desc.form_id.to_le_bytes());
        meta[16..20].copy_from_slice(&desc.flags.to_le_bytes());
        meta[20..24].copy_from_slice(&(payload.len() as u32).to_le_bytes());

        self.crc.update(&meta);
        self.fnv64 = fnv1a_update(self.fnv64, &meta);
        if !payload.is_empty() {
            self.crc.update(payload);
            self.fnv64 = fnv1a_update(self.fnv64, payload);
        }
        self.record_count += 1;
        self.total_payload_bytes += payload.len() as u64;
    }

    fn crc32(&self) -> u32 {
        self.crc.sum()
    }
}

fn fnv1a_update(mut h: u64, bytes: &[u8]) -> u64 {
    const PRIME: u64 = 1099511628211u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(PRIME);
    }
    h
}

fn build_l_parity_fixture() -> (
    Vec<u8>,
    Vec<(LabRecordDescriptor, Vec<u8>)>,
    LabStreamDigest,
) {
    let group_tags: [[u8; 4]; 4] = [*b"LAND", *b"CELL", *b"NAVM", *b"NPC_"];
    let mut bytes = Vec::new();
    let mut expected_items = Vec::new();
    let mut digest = LabStreamDigest::new();

    let tes4 = make_tes4(24);
    let tes4_payload = tes4[24..].to_vec();
    let tes4_desc = LabRecordDescriptor {
        seq_index: 0,
        file_offset: 0,
        payload_offset: 24,
        type4: u32::from_le_bytes(*b"TES4"),
        form_id: 0,
        flags: 0,
        payload_size: tes4_payload.len() as u32,
        declared_uncompressed_size: tes4_payload.len() as u32,
        is_compressed: false,
    };
    digest.update(&tes4_desc, &tes4_payload);
    expected_items.push((tes4_desc, tes4_payload));
    bytes.extend_from_slice(&tes4);

    let dup_raw = make_sample_subrecord_body("SharedCompressedTemplate", 4096);
    let dup_stream = zlib_compress_level(&dup_raw, Compression::default());

    let mut next_seq = 1u64;
    let mut next_fid = 0x0000_0800u32;

    for (g_idx, tag) in group_tags.iter().enumerate() {
        let mut group_children = Vec::new();
        let group_header_offset = bytes.len() as u64;
        let mut rel_off = 24u64;

        for i in 0..6usize {
            let form_id = next_fid;
            next_fid += 1;
            let file_offset = group_header_offset + rel_off;
            let payload_offset = file_offset + 24;

            if i % 2 == 0 {
                let raw = make_sample_subrecord_body(&format!("U_{}_{}", g_idx, i), 96 + i * 37);
                let rec = make_record(tag, 0, form_id, 0, 0, 131, 0, &raw);
                let desc = LabRecordDescriptor {
                    seq_index: next_seq,
                    file_offset,
                    payload_offset,
                    type4: u32::from_le_bytes(*tag),
                    form_id,
                    flags: 0,
                    payload_size: raw.len() as u32,
                    declared_uncompressed_size: raw.len() as u32,
                    is_compressed: false,
                };
                next_seq += 1;
                digest.update(&desc, &raw);
                expected_items.push((desc, raw));
                rel_off += rec.len() as u64;
                group_children.extend_from_slice(&rec);
            } else {
                let (raw, stream) = if i == 5 {
                    (dup_raw.clone(), dup_stream.clone())
                } else {
                    let body =
                        make_sample_subrecord_body(&format!("C_{}_{}", g_idx, i), 4096 + i * 512);
                    let comp = zlib_compress_level(&body, Compression::default());
                    (body, comp)
                };
                let rec =
                    make_compressed_record_with_stream(tag, form_id, raw.len() as u32, &stream);
                let payload_size = (4 + stream.len()) as u32;
                let desc = LabRecordDescriptor {
                    seq_index: next_seq,
                    file_offset,
                    payload_offset,
                    type4: u32::from_le_bytes(*tag),
                    form_id,
                    flags: RECORD_FLAG_COMPRESSED,
                    payload_size,
                    declared_uncompressed_size: raw.len() as u32,
                    is_compressed: true,
                };
                next_seq += 1;
                digest.update(&desc, &raw);
                expected_items.push((desc, raw));
                rel_off += rec.len() as u64;
                group_children.extend_from_slice(&rec);
            }
        }

        let grp = make_group(*tag, 0, &group_children);
        bytes.extend_from_slice(&grp);
    }

    (bytes, expected_items, digest)
}

fn reference_sequential_decode(
    plugin: &[u8],
    expected: &[(LabRecordDescriptor, Vec<u8>)],
) -> LabStreamDigest {
    let mut digest = LabStreamDigest::new();
    for (desc, _) in expected {
        let p_start = desc.payload_offset as usize;
        let p_end = p_start + desc.payload_size as usize;
        let raw_payload = &plugin[p_start..p_end];
        if desc.is_compressed {
            let declared = u32::from_le_bytes([
                raw_payload[0],
                raw_payload[1],
                raw_payload[2],
                raw_payload[3],
            ]);
            assert_eq!(declared, desc.declared_uncompressed_size);
            let mut z = ZlibDecoder::new(&raw_payload[4..]);
            let mut decoded = Vec::new();
            z.read_to_end(&mut decoded).unwrap();
            assert_eq!(decoded.len(), declared as usize);
            digest.update(desc, &decoded);
        } else {
            digest.update(desc, raw_payload);
        }
    }
    digest
}

#[test]
fn w1_descriptors_order_tes4_and_exact_bytes_match_source_model() {
    let (plugin, expected_items, fixture_digest) = build_l_parity_fixture();
    let ref_digest = reference_sequential_decode(&plugin, &expected_items);
    assert_eq!(ref_digest.record_count, fixture_digest.record_count);
    assert_eq!(
        ref_digest.total_payload_bytes,
        fixture_digest.total_payload_bytes
    );
    assert_eq!(ref_digest.crc32(), fixture_digest.crc32());
    assert_eq!(ref_digest.fnv64, fixture_digest.fnv64);

    let mem = MemorySource::from_vec(plugin.clone(), SourceGeneration::new(900));
    let mut win_mem = ReadWindow::new(4096, &WindowBudget::default_autonomous()).unwrap();
    let mut dec_mem = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut mem_digest = LabStreamDigest::new();
    let mut mem_items = Vec::new();

    walk_and_decode_source_for_publication(
        &mem,
        &mut win_mem,
        &mut dec_mem,
        Limits::load_lab_default(),
        SubrecordPolicy::Strict,
        None,
        |view| {
            let b = view.binding();
            let desc = LabRecordDescriptor {
                seq_index: b.record_seq,
                file_offset: b.header_span.offset,
                payload_offset: b.payload_span.offset,
                type4: b.header.record_type.to_u32_le(),
                form_id: b.header.form_id,
                flags: b.header.flags,
                payload_size: b.header.data_size,
                declared_uncompressed_size: b
                    .compressed_envelope
                    .map_or(b.header.data_size, |e| e.declared_uncompressed_size),
                is_compressed: b.is_compressed(),
            };
            mem_digest.update(&desc, view.body());
            mem_items.push((desc, view.body().to_vec()));
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(mem_items, expected_items);
    assert_eq!(mem_digest.record_count, ref_digest.record_count);
    assert_eq!(
        mem_digest.total_payload_bytes,
        ref_digest.total_payload_bytes
    );
    assert_eq!(mem_digest.crc32(), ref_digest.crc32());
    assert_eq!(mem_digest.fnv64, ref_digest.fnv64);

    let guard = TempFileGuard::write("l_parity_file", &plugin);
    let mut file_src =
        FileSource::open_autonomous(&guard.path, SourceGeneration::new(901)).unwrap();
    let mut win_small = ReadWindow::new(512, &WindowBudget::default_autonomous()).unwrap();
    let mut dec_file = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut file_digest = LabStreamDigest::new();
    let mut file_items = Vec::new();

    walk_and_decode_source(
        &file_src,
        &mut win_small,
        &mut dec_file,
        Limits::load_lab_default(),
        SubrecordPolicy::Strict,
        None,
        |view| {
            let b = view.binding();
            let desc = LabRecordDescriptor {
                seq_index: b.record_seq,
                file_offset: b.header_span.offset,
                payload_offset: b.payload_span.offset,
                type4: b.header.record_type.to_u32_le(),
                form_id: b.header.form_id,
                flags: b.header.flags,
                payload_size: b.header.data_size,
                declared_uncompressed_size: b
                    .compressed_envelope
                    .map_or(b.header.data_size, |e| e.declared_uncompressed_size),
                is_compressed: b.is_compressed(),
            };
            file_digest.update(&desc, view.body());
            file_items.push((desc, view.body().to_vec()));
            Ok(())
        },
    )
    .unwrap();
    file_src.close();

    assert_eq!(file_items, expected_items);
    assert_eq!(file_digest.crc32(), ref_digest.crc32());
    assert_eq!(file_digest.fnv64, ref_digest.fnv64);
}

#[test]
fn rust_errors_follow_l_source_contract() {
    let raw = b"ZlibRuntimeParityPayload0123456789";
    let comp = zlib_compress_level(raw, Compression::default());

    let mut trailing = comp.clone();
    trailing.push(0xAA);
    let mut bad_hdr = comp.clone();
    bad_hdr[0] ^= 0xFF;
    let mut mid_corrupt = comp.clone();
    let mid = mid_corrupt.len() / 2;
    mid_corrupt[mid] ^= 0xFF;

    let r_buf_small =
        make_compressed_record_with_stream(b"MISC", 0x9101, (raw.len() - 1) as u32, &comp);
    let r_len_mismatch =
        make_compressed_record_with_stream(b"MISC", 0x9102, (raw.len() + 1) as u32, &comp);
    let r_trailing =
        make_compressed_record_with_stream(b"MISC", 0x9103, raw.len() as u32, &trailing);
    let r_bad_hdr = make_compressed_record_with_stream(b"MISC", 0x9104, raw.len() as u32, &bad_hdr);
    let r_mid = make_compressed_record_with_stream(b"MISC", 0x9105, raw.len() as u32, &mid_corrupt);

    let plugin =
        wrap_records_in_plugin(&[r_buf_small, r_len_mismatch, r_trailing, r_bad_hdr, r_mid]);
    let parsed = extract_records(&plugin);
    let mem = MemorySource::from_vec(plugin, SourceGeneration::new(910));
    let mut dec = RecordDecoder::new(DecodeLimits::load_lab_default()).unwrap();

    let e1 = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[1]).unwrap();
    assert!(matches!(
        dec.decode_from_memory_source(&mem, &e1, None)
            .unwrap_err()
            .kind,
        DecodeErrorKind::OutputSizeExceeded { .. }
    ));

    let e2 = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[2]).unwrap();
    assert!(matches!(
        dec.decode_from_memory_source(&mem, &e2, None)
            .unwrap_err()
            .kind,
        DecodeErrorKind::OutputSizeMismatch { .. }
    ));

    let e3 = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[3]).unwrap();
    assert!(matches!(
        dec.decode_from_memory_source(&mem, &e3, None)
            .unwrap_err()
            .kind,
        DecodeErrorKind::TrailingCompressedBytes { .. }
    ));

    let e4 = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[4]).unwrap();
    assert!(matches!(
        dec.decode_from_memory_source(&mem, &e4, None)
            .unwrap_err()
            .kind,
        DecodeErrorKind::InvalidZlibHeader { .. }
    ));

    let e5 = VerifiedRecordEnvelope::from_memory_source(&mem, &parsed[5]).unwrap();
    assert!(dec.decode_from_memory_source(&mem, &e5, None).is_err());
}

#[test]
fn w1_matches_native_l_descriptors_and_every_payload_byte() {
    use std::fmt::Write;
    let bytes = include_bytes!("fixtures/l-w1/plugin.bin");
    let source = MemorySource::from_vec(bytes.to_vec(), SourceGeneration::new(911));
    let mut window = ReadWindow::new(48, &WindowBudget::default_autonomous()).unwrap();
    let mut decoder = RecordDecoder::new(DecodeLimits::strict_subrecords()).unwrap();
    let mut actual = String::new();
    walk_and_decode_source(
        &source,
        &mut window,
        &mut decoder,
        Limits::load_lab_default(),
        SubrecordPolicy::Deferred,
        None,
        |v| {
            let b = v.binding();
            write!(
                actual,
                "{} {} {} {} {} {} {} {} {}:",
                b.record_seq,
                b.header_span.offset,
                b.payload_span.offset,
                b.header.record_type.to_u32_le(),
                b.header.form_id,
                b.header.flags,
                b.header.data_size,
                b.compressed_envelope
                    .map_or(b.header.data_size, |e| e.declared_uncompressed_size),
                u8::from(b.is_compressed())
            )
            .unwrap();
            for byte in v.body() {
                write!(actual, "{byte:02x}").unwrap();
            }
            actual.push('\n');
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        actual.lines().collect::<Vec<_>>(),
        include_str!("fixtures/l-w1/expected.txt")
            .lines()
            .collect::<Vec<_>>()
    );
}
