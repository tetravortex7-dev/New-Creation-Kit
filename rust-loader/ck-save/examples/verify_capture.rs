#[path = "../tests/support/mod.rs"]
mod support;

use ck_edit::Editor;
use ck_save::save_copy;
use ck_session::Session;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use support::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input_path = std::env::args_os()
        .nth(1)
        .ok_or("local Fallout4.esm path required")?;
    let mut file = File::open(input_path)?;
    assert_eq!(file.metadata()?.len(), 330776576);
    let mut groups = Vec::new();
    for (tag, locations) in [
        (
            b"KYWD",
            [
                (146504, 115, 0x24a405u32),
                (173001, 102, 0x24a1c2),
                (173103, 115, 0x24a1bf),
            ],
        ),
        (
            b"FLST",
            [
                (324657233, 99, 0x24a404u32),
                (324657547, 99, 0x24a1c6),
                (324657646, 106, 0x24a1c0),
            ],
        ),
    ] {
        let mut rows = Vec::new();
        for (offset, len, id) in locations {
            file.seek(SeekFrom::Start(offset))?;
            let mut data = vec![0; len];
            file.read_exact(&mut data)?;
            assert_eq!(&data[..4], tag);
            assert_eq!(data[12..16], id.to_le_bytes());
            assert_eq!(data[4..8], ((len - 24) as u32).to_le_bytes());
            assert_eq!(data[20..22], 131u16.to_le_bytes());
            rows.push(data);
        }
        if tag == b"FLST" {
            rows.push(list(0x280000, &[0x24a1c2, 0x24a1bf]));
        }
        groups.push((tag, rows));
    }
    let original = env(&[], &groups);
    let source = src(original.clone());
    let inputs = [input(b"Capture.esp", &source, true)];
    let mut session = Session::new(1, 32 << 20);
    let view = session.load(&[inputs[0].plugin()]).unwrap();
    let mut editor = Editor::new(&mut session, 4).unwrap();
    let t = Temp::new();
    assert_eq!(
        std::fs::read(
            save_copy(&editor, &inputs, &t.0, "unedited", 16384, 32 << 20)
                .unwrap()
                .output
        )?,
        original
    );
    assert!(edit(&mut editor, find(&view, 0x24a1c0), 0, 1).is_err());
    edit(&mut editor, find(&view, 0x280000), 0, 1).unwrap();
    let change = editor.changes().next().unwrap();
    let at = change.file_offset as usize;
    let mut expected = original.clone();
    expected[at..at + 4].copy_from_slice(&0x24a1bfu32.to_le_bytes());
    let saved = save_copy(&editor, &inputs, &t.0, "edited", 16384, 32 << 20).unwrap();
    assert_eq!(std::fs::read(saved.output)?, expected);
    assert_eq!(source.as_slice(), original);
    println!("PASS: six original read-only records in a miniature envelope; no-op export byte-exact; mixed schema refused; one synthetic FLST edit exported and reloaded. Source untouched, temporary exports removed at exit.");
    Ok(())
}
