pub const HEADER: u64 = 0x13732D7;
pub fn installed_fields(record: &[u8]) -> Vec<(&str, u64, &[u8])> {
    assert_eq!(&record[..4], b"TREE");
    assert_eq!(&record[4..8], &174u32.to_le_bytes());
    assert_eq!(&record[8..12], &[0; 4]);
    assert_eq!(&record[12..16], &0x4d13u32.to_le_bytes());
    assert_eq!(&record[20..22], &126u16.to_le_bytes());
    let body = &record[24..];
    assert_eq!(
        super::sha256_hex(body),
        "dc1831828059ed893b8644c7779c2ac15558fab957e6dd787b19a893b69209a3"
    );
    let mut offset = 0;
    let mut fields = Vec::new();
    for (tag, len, hash) in [
        (
            "EDID",
            12,
            "818c4980715692e399e58bfe16ac4822dc0d32af63efbed716ed8b4d46cf12d7",
        ),
        (
            "OBND",
            12,
            "15ec7bf0b50732b49f8228e07d24365338f9e3ab994b00af08e5a3bffe55fd8b",
        ),
        (
            "MODL",
            46,
            "d57381676550833be57fd58ac487be4648ddf14c027dbeaa0c0a8b51ac406c40",
        ),
        (
            "MODT",
            16,
            "59d5966c96af7ecad5c9d2918d6582d102b2c67f6b765ea28ac24371ab4f93be",
        ),
        (
            "PFPC",
            4,
            "df3f619804a92fdb4057192dc43dd748ea778adc52bc498ce80524c014b81119",
        ),
        (
            "CNAM",
            48,
            "1d580f6cc080dcf710522f246c71dd4c7c99b6757acbc6a5b65df5d2ec1a421e",
        ),
    ] {
        assert_eq!(&body[offset..offset + 4], tag.as_bytes());
        assert_eq!(
            u16::from_le_bytes(body[offset + 4..offset + 6].try_into().unwrap()) as usize,
            len
        );
        offset += 6;
        let b = &body[offset..offset + len];
        assert_eq!(super::sha256_hex(b), hash);
        if matches!(tag, "EDID" | "MODL") {
            assert!(matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)));
        }
        fields.push((tag, HEADER + 24 + offset as u64, b));
        offset += len;
    }
    assert_eq!(offset, body.len());
    fields
}
