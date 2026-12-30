pub const HEADER: u64 = 2668846;
pub fn installed_fields(record: &[u8]) -> Vec<(&str, u64, &[u8])> {
    assert_eq!(&record[..4], b"SOUN");
    assert_eq!(&record[4..8], &90u32.to_le_bytes());
    assert_eq!(&record[8..12], &[0; 4]);
    assert_eq!(&record[12..16], &0x22bec0u32.to_le_bytes());
    assert_eq!(&record[20..22], &131u16.to_le_bytes());
    let body = &record[24..];
    assert_eq!(
        super::sha256_hex(body),
        "94bb6bcd389c90d375495b9710c566ea9fe41e6aa064852549f80ae19bb25ed0"
    );
    let fields = framing(body, HEADER);
    assert_eq!(
        fields.iter().map(|f| f.0).collect::<Vec<_>>(),
        ["EDID", "OBND", "SDSC", "REPT"]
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
            "REPT" => assert_eq!(len, 9),
            "SDSC" => assert_eq!(len, 4),
            "EDID" => {
                assert!(matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)))
            }
            _ => panic!(),
        }
        fields.push((tag, header + 24 + offset as u64, b));
        offset += len;
    }
    fields
}
