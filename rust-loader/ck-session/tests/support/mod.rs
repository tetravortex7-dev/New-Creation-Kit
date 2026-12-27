use ck_format::{FourCc, HedrFields, FILE_FLAG_ESM};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::Plugin;

pub fn sub(tag: [u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

pub fn record(tag: [u8; 4], id: u32, flags: u32, body: &[u8]) -> Vec<u8> {
    [
        &tag[..],
        &(body.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}

pub fn source(groups: Vec<(FourCc, Vec<Vec<u8>>)>) -> MemorySource {
    let mut hedr = Vec::new();
    HedrFields {
        version_bits: 0.95f32.to_bits(),
        num_records: groups.iter().map(|(_, v)| v.len() as u32).sum(),
        next_form_id: 0x800,
    }
    .write_to(&mut hedr);
    let mut bytes = record(*b"TES4", 0, FILE_FLAG_ESM, &sub(*b"HEDR", &hedr));
    for (kind, records) in groups {
        let body = records.concat();
        bytes.extend(
            [
                &b"GRUP"[..],
                &((body.len() + 24) as u32).to_le_bytes(),
                &kind.0,
                &[0; 12],
                &body,
            ]
            .concat(),
        );
    }
    MemorySource::from_vec(bytes, SourceGeneration::new(1))
}

pub fn plugin(source: &(dyn ck_io::ByteSource + Sync)) -> Plugin<'_> {
    Plugin {
        name: b"Projection.esm",
        revision: Some(SourceRevision(7)),
        active: false,
        source,
    }
}
