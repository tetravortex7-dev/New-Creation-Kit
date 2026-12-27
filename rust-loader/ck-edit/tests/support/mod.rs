use ck_format::HedrFields;
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Plugin, View};
use ck_store::FormHandle;

pub fn sub(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [&tag[..], &(value.len() as u16).to_le_bytes(), value].concat()
}
pub fn record(tag: &[u8; 4], id: u32, body: &[u8]) -> Vec<u8> {
    [
        &tag[..],
        &(body.len() as u32).to_le_bytes(),
        &[0; 4],
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}
pub fn envelope(groups: &[(&[u8; 4], Vec<Vec<u8>>)]) -> Vec<u8> {
    let mut hedr = Vec::new();
    HedrFields {
        version_bits: 0.95f32.to_bits(),
        num_records: groups.iter().map(|(_, r)| r.len() as u32).sum(),
        next_form_id: 0x300000,
    }
    .write_to(&mut hedr);
    let mut bytes = record(b"TES4", 0, &sub(b"HEDR", &hedr));
    for (tag, rows) in groups {
        let body = rows.concat();
        bytes.extend(
            [
                &b"GRUP"[..],
                &((body.len() + 24) as u32).to_le_bytes(),
                &tag[..],
                &[0; 12],
                &body,
            ]
            .concat(),
        );
    }
    bytes
}
pub fn source(bytes: Vec<u8>) -> MemorySource {
    MemorySource::from_vec(bytes, SourceGeneration::new(1))
}
pub fn plugin(src: &MemorySource, active: bool) -> Plugin<'_> {
    Plugin {
        name: b"Draft.esp",
        revision: Some(SourceRevision(7)),
        active,
        source: src,
    }
}
pub fn find(view: &View, id: u32) -> FormHandle {
    let reg = view.registry();
    view.forms()
        .iter()
        .find(|f| {
            reg.version(f.winner.active_version().unwrap())
                .unwrap()
                .raw_form_id()
                == id
        })
        .unwrap()
        .handle
}
