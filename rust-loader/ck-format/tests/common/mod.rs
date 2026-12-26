#![allow(dead_code)]

use ck_format::{
    GroupHeader, HedrFields, RecordHeader, FOURCC_DATA, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4,
    FOURCC_XXXX, RECORD_FLAG_COMPRESSED,
};

pub struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 1 } else { seed },
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(2685821657736338717)
    }

    pub fn range_u32(&mut self, lo: u32, hi: u32) -> u32 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo) as u64 + 1;
        lo + (self.next_u64() % span) as u32
    }

    pub fn range_usize(&mut self, lo: usize, hi: usize) -> usize {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo) as u64 + 1;
        lo + (self.next_u64() % span) as usize
    }

    pub fn fill_bytes(&mut self, dst: &mut [u8]) {
        for b in dst.iter_mut() {
            *b = (self.next_u64() & 0xFF) as u8;
        }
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

pub fn make_record(header: RecordHeader, payload: &[u8]) -> Vec<u8> {
    let mut h = header;
    h.data_size = u32::try_from(payload.len()).expect("record payload u32");
    let mut out = Vec::with_capacity(24 + payload.len());
    h.write_to(&mut out);
    out.extend_from_slice(payload);
    out
}

pub fn make_compressed_record(
    mut header: RecordHeader,
    declared_uncompressed_size: u32,
    raw_stream: &[u8],
) -> Vec<u8> {
    header.flags |= RECORD_FLAG_COMPRESSED;
    let mut payload = Vec::with_capacity(4 + raw_stream.len());
    payload.extend_from_slice(&declared_uncompressed_size.to_le_bytes());
    payload.extend_from_slice(raw_stream);
    make_record(header, &payload)
}

pub fn make_group(label: [u8; 4], group_type_raw: i32, tail: [u8; 8], children: &[u8]) -> Vec<u8> {
    let size = u32::try_from(24 + children.len()).expect("group u32 size");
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

pub fn make_tes4_with_extras(
    flags: u32,
    hedr: HedrFields,
    masters: &[(&[u8], Option<u64>)],
    extra_subrecords: &[([u8; 4], &[u8])],
) -> Vec<u8> {
    let mut payload = Vec::new();
    let mut hedr_data = Vec::with_capacity(12);
    hedr.write_to(&mut hedr_data);
    append_subrecord(&mut payload, FOURCC_HEDR.0, &hedr_data);
    for (name, data_opt) in masters {
        append_subrecord(&mut payload, FOURCC_MAST.0, name);
        if let Some(v) = data_opt {
            append_subrecord(&mut payload, FOURCC_DATA.0, &v.to_le_bytes());
        }
    }
    for (tag, data) in extra_subrecords {
        append_subrecord(&mut payload, *tag, data);
    }
    let header = RecordHeader {
        record_type: FOURCC_TES4,
        data_size: payload.len() as u32,
        flags,
        form_id: 0,
        timestamp: 0,
        version_control_info: 0,
        internal_version: 131,
        unknown: 0,
    };
    make_record(header, &payload)
}

pub fn make_minimal_tes4() -> Vec<u8> {
    make_tes4_with_extras(
        0,
        HedrFields {
            version_bits: 1.0f32.to_bits(),
            num_records: 0,
            next_form_id: 0x800,
        },
        &[],
        &[],
    )
}

pub fn load_lab_meta_fnv64(records: &[(u64, [u8; 4], u32, u32, &[u8])]) -> u64 {
    let mut state: u64 = 14695981039346656037;
    let prime: u64 = 1099511628211;
    for &(seq, tag, form_id, flags, payload) in records {
        let mut meta = [0u8; 24];
        meta[0..8].copy_from_slice(&seq.to_le_bytes());
        meta[8..12].copy_from_slice(&tag);
        meta[12..16].copy_from_slice(&form_id.to_le_bytes());
        meta[16..20].copy_from_slice(&flags.to_le_bytes());
        meta[20..24].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        for &b in meta.iter().chain(payload.iter()) {
            state ^= b as u64;
            state = state.wrapping_mul(prime);
        }
    }
    state
}
