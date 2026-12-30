pub const HEADER: u64 = 0x13603425;
pub fn installed_fields(record: &[u8]) -> Vec<(&str, u64, &[u8])> {
    assert_eq!(&record[..4], b"ADDN");
    assert_eq!(&record[4..8], &138u32.to_le_bytes());
    assert_eq!(&record[8..12], &[0; 4]);
    assert_eq!(&record[12..16], &0x24a1c7u32.to_le_bytes());
    assert_eq!(&record[20..22], &131u16.to_le_bytes());
    let body = &record[24..];
    assert_eq!(
        super::sha256_hex(body),
        "c885177634d5ddbfab5551e19f5e9e4f0c5e391157e12ed1c27f7c5e583ac15b"
    );
    let fields = framing(body, HEADER);
    assert_eq!(
        fields.iter().map(|f| f.0).collect::<Vec<_>>(),
        ["EDID", "OBND", "MODL", "MODT", "DATA", "SNAM", "LNAM", "DNAM"]
    );
    fields
}

pub fn framing(body: &[u8], header: u64) -> Vec<(&str, u64, &[u8])> {
    framing_version(body, header, 131)
}
pub fn framing_version(body: &[u8], header: u64, version: u16) -> Vec<(&str, u64, &[u8])> {
    let mut offset = 0;
    let mut fields = Vec::new();
    while offset < body.len() {
        let tag = std::str::from_utf8(&body[offset..offset + 4]).unwrap();
        let len = u16::from_le_bytes(body[offset + 4..offset + 6].try_into().unwrap()) as usize;
        offset += 6;
        let b = &body[offset..offset + len];
        match tag {
            "OBND" => assert_eq!(len, 12),
            "MODT" if version != 131 => (),
            "MODT" => assert!(matches!(len, 20 | 32 | 44 | 56 | 68 | 80 | 92)),
            "DATA" | "SNAM" | "LNAM" | "DNAM" => assert_eq!(len, 4),
            "EDID" | "MODL" => {
                assert!(matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)))
            }
            _ => panic!(),
        }
        fields.push((tag, header + 24 + offset as u64, b));
        offset += len;
    }
    fields
}

pub const LEGACY_ANCHORS: [(u16, u64, u64, u32, usize, &str); 3] = [
    (
        72,
        1516165,
        0x1360bddd,
        0x862e4,
        114,
        "a81c6bb73fa8f23a88a4f7168e29d4a85cec58689f3443fd9ca728c2ea3351e0",
    ),
    (
        122,
        1516122,
        0x1360a0b4,
        0x15bdad,
        208,
        "c5d399657075e4cc032e08e1378874e4cf6ddb3a16689798583e4a583320d22d",
    ),
    (
        128,
        1516008,
        0x1360581a,
        0x217862,
        68,
        "50c783e1064eb6f0f2860146ec890a67aec4bd276255880b40adda9b9dcfde67",
    ),
];
