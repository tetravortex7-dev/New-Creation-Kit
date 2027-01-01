pub fn files() -> [(&'static str, Vec<u8>); 3] {
    fn plugin(child: bool) -> Vec<u8> {
        let mut body = b"HEDR\x0c\x00".to_vec();
        body.extend(1f32.to_le_bytes());
        body.extend(if child { 5u32 } else { 2 }.to_le_bytes());
        body.extend(if child { 0x802u32 } else { 0x801 }.to_le_bytes());
        if child {
            for name in [b"Z29.esm\0", b"A29.esm\0"] {
                body.extend(b"MAST\x08\x00");
                body.extend(name);
                body.extend(b"DATA\x08\x00");
                body.extend([0; 8]);
            }
        }
        let mut bytes = b"TES4".to_vec();
        bytes.extend((body.len() as u32).to_le_bytes());
        bytes.extend(u32::from(!child).to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend(131u32.to_le_bytes());
        bytes.extend(body);
        let mut records = Vec::<u8>::new();
        let rows = if child {
            vec![
                (0x800u32, "Pair"),
                (0x01000800, "Pair"),
                (0x02000800, "PairMore"),
                (0x02000801, "NotPair"),
            ]
        } else {
            vec![(0x800, "Original")]
        };
        for (id, name) in rows {
            records.extend(b"GLOB");
            records.extend((17 + name.len() as u32).to_le_bytes());
            records.extend([0; 4]);
            records.extend(id.to_le_bytes());
            records.extend([0, 0, 0, 0, 131, 0, 0, 0]);
            records.extend(b"EDID");
            records.extend((1 + name.len() as u16).to_le_bytes());
            records.extend(name.as_bytes());
            records.extend(b"\0FLTV\x04\x00");
            records.extend(1f32.to_le_bytes());
        }
        bytes.extend(b"GRUP");
        bytes.extend((24 + records.len() as u32).to_le_bytes());
        bytes.extend(b"GLOB");
        bytes.extend([0; 12]);
        bytes.extend(records);
        bytes
    }
    [
        ("Z29.esm", plugin(false)),
        ("A29.esm", plugin(false)),
        ("M29.esp", plugin(true)),
    ]
}
pub const SCRIPT: &str = "catalog winner=M29.esp edid=PAIR mode=exact limit=1
expect_err next winner=A29.esm
expect_err next mode=prefix
expect_err next mode=bad
next edid=pair winner=m29.ESP candidates=2
next
catalog winner=M29.esp mode=prefix edid=Pair
catalog winner=M29.esp mode=contains edid=Pair
catalog ns=Z29.esm winner=M29.esp local=800 scope=native_only type=GLOB edid=Pair mode=exact
select Z29.esm:800
inspect
catalog winner=A29.esm
expect_err catalog mode=exact
catalog edid=Pair";

pub fn verify(lines: &[String]) {
    assert!(lines[0].contains("scanned=1 returned=1 cumulative=1 has_more=true"));
    assert!(
        lines[1].contains("form=a29.esm:000800")
            && lines[1].contains("winner_plugin=m29.esp")
            && lines[1].contains("edid=proven(\"Pair\")")
    );
    assert!(lines[2].contains("scanned=2 returned=0 cumulative=1 has_more=true"));
    assert!(lines[3].contains("scanned=1 returned=1 cumulative=2 has_more=false"));
    assert!(lines[4].contains("form=z29.esm:000800"));
    assert!(lines[5].contains("scanned=4 returned=3"));
    assert!(lines[9].contains("scanned=4 returned=4"));
    assert!(lines[14].contains("scanned=1 returned=1"));
    assert!(lines[15].contains("form=z29.esm:000800"));
    assert!(
        lines[16].contains("cmd=select status=ok") && lines[16].contains("form=z29.esm:000800")
    );
    assert!(
        lines[17].contains("cmd=inspect status=ok") && lines[17].contains("form=z29.esm:000800")
    );
    assert!(lines[lines.len() - 2].contains("scanned=4 returned=0"));
    assert!(lines.last().unwrap().contains("scanned=0 returned=0 cumulative=0 has_more=false edid_availability=unavailable_no_proven_edids"));
}
