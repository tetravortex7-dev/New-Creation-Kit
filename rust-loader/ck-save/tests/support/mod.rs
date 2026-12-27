#![allow(dead_code)]
use ck_edit::{Editor, Operation};
use ck_io::{MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_save::Input;
use ck_session::View;
use ck_store::FormHandle;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn sub(tag: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    [&tag[..], &(bytes.len() as u16).to_le_bytes(), bytes].concat()
}
pub fn rec(tag: &[u8; 4], id: u32, body: &[u8]) -> Vec<u8> {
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
pub fn env(masters: &[&[u8]], groups: &[(&[u8; 4], Vec<Vec<u8>>)]) -> Vec<u8> {
    let mut h = Vec::new();
    ck_format::HedrFields {
        version_bits: 0.95f32.to_bits(),
        num_records: groups.iter().map(|(_, r)| r.len() as u32).sum(),
        next_form_id: 0x300000,
    }
    .write_to(&mut h);
    let mut header = sub(b"HEDR", &h);
    for m in masters {
        header.extend(sub(b"MAST", &[&m[..], &[0]].concat()));
        header.extend(sub(b"DATA", &[0; 8]));
    }
    let mut out = rec(b"TES4", 0, &header);
    for (tag, rows) in groups {
        let data = rows.concat();
        out.extend(
            [
                &b"GRUP"[..],
                &((24 + data.len()) as u32).to_le_bytes(),
                &tag[..],
                &[0; 12],
                &data,
            ]
            .concat(),
        );
    }
    out
}
pub fn list(owner: u32, values: &[u32]) -> Vec<u8> {
    rec(
        b"FLST",
        owner,
        &values
            .iter()
            .flat_map(|x| sub(b"LNAM", &x.to_le_bytes()))
            .collect::<Vec<_>>(),
    )
}
pub fn sample() -> Vec<u8> {
    env(
        &[],
        &[
            (
                b"KYWD",
                vec![rec(b"KYWD", 0x810, &[]), rec(b"KYWD", 0x811, &[])],
            ),
            (
                b"FLST",
                vec![
                    list(0x812, &[0x810, 0x810, 0x811]),
                    list(0x813, &[0x810, 0x811]),
                ],
            ),
        ],
    )
}
pub fn src(v: Vec<u8>) -> MemorySource {
    MemorySource::from_vec(v, SourceGeneration::new(4))
}
pub fn input<'a>(name: &'a [u8], s: &'a MemorySource, active: bool) -> Input<'a> {
    Input {
        name,
        revision: SourceRevision(10),
        source: s,
        active,
    }
}
pub fn find(view: &View, id: u32) -> FormHandle {
    view.forms()
        .iter()
        .find(|r| {
            r.winner
                .active_version()
                .and_then(|v| view.registry().version(v).ok())
                .is_some_and(|v| v.raw_form_id() == id)
        })
        .unwrap()
        .handle
}
pub fn edit(
    e: &mut Editor<'_>,
    owner: FormHandle,
    idx: usize,
    from: usize,
) -> Result<(), ck_edit::Error> {
    e.apply(
        &e.revision(),
        Operation::ReplaceListSlot {
            form: owner,
            index: idx,
            original_value_from: from,
        },
    )
    .map(|_| ())
}

pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        loop {
            let p = std::env::temp_dir().join(format!(
                "ck-save-fixture-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&p) {
                Ok(_) => return Self(p),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        for entry in std::fs::read_dir(&self.0).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                for f in std::fs::read_dir(&p).unwrap().flatten() {
                    std::fs::remove_file(f.path()).unwrap();
                }
                std::fs::remove_dir(p).unwrap();
            } else {
                std::fs::remove_file(p).unwrap();
            }
        }
        std::fs::remove_dir(&self.0).unwrap();
    }
}
