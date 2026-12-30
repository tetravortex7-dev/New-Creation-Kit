pub const HEADER: u64 = 0x9caf7;
pub fn installed_fields(record: &[u8]) -> Vec<(&str, u64, &[u8])> {
    assert_eq!(&record[..4], b"TXST");
    assert_eq!(&record[4..8], &279u32.to_le_bytes());
    assert_eq!(&record[8..12], &[0; 4]);
    assert_eq!(&record[12..16], &0x10742fu32.to_le_bytes());
    assert_eq!(&record[20..22], &131u16.to_le_bytes());
    let body = &record[24..];
    assert_eq!(
        super::sha256_hex(body),
        "c3ab4429865c211db62b3287f7fe48167aa587cbd019151062da7d936c6442be"
    );
    let fields = framing(body, HEADER);
    assert_eq!(
        fields
            .iter()
            .map(|(t, _, b)| (*t, b.len()))
            .collect::<Vec<_>>(),
        [
            ("EDID", 14),
            ("OBND", 12),
            ("TX00", 35),
            ("TX01", 35),
            ("TX04", 48),
            ("TX02", 50),
            ("TX07", 35),
            ("DNAM", 2)
        ]
    );
    assert_eq!(
        super::sha256_hex(fields[4].2),
        "fef47bf3602a81911eff66c9ae9268a560d1ef3d56f81f2b8cc973a5c9d57e37"
    );
    assert_eq!(
        super::sha256_hex(fields[5].2),
        "e957ee2cb78aec1311bd34afadfd2f171f2bbebdd0a15a3e6b2e618db040cf9d"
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
            "DODT" => assert_eq!(len, 36),
            "DNAM" => assert_eq!(len, 2),
            "EDID" | "MNAM" | "TX00" | "TX01" | "TX02" | "TX03" | "TX04" | "TX05" | "TX07" => {
                assert!(matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)))
            }
            _ => panic!(),
        }
        fields.push((tag, header + 24 + offset as u64, b));
        offset += len;
    }
    fields
}
