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
    let mut offset = 0;
    let mut fields = Vec::new();
    while offset < body.len() {
        let tag = std::str::from_utf8(&body[offset..offset + 4]).unwrap();
        let len = u16::from_le_bytes(body[offset + 4..offset + 6].try_into().unwrap()) as usize;
        offset += 6;
        let b = &body[offset..offset + len];
        match tag {
            "OBND" => assert_eq!(len, 12),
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
