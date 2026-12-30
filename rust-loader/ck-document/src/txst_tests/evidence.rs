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

pub const LEGACY_DIGESTS: &[(u16, u32, u64, usize, &str)] = &[
    (
        60,
        0x00046e60,
        7727,
        192,
        "5e9b4176fa38ebc12a17fb8749e35cb230231de57af35f6c7044cab1dffa924b",
    ),
    (
        64,
        0x0006ab32,
        7722,
        171,
        "ec99c0f839ee5b6392b92a399d6b739cd6de8836341dd28f28de88d8aec2a976",
    ),
    (
        124,
        0x001cf45f,
        7521,
        211,
        "de5f480ba1775bd4b7093e9837a9b66dfdf27476c44763175e10da1fdaed4016",
    ),
    (
        126,
        0x000a96c1,
        7541,
        246,
        "24cd5c47333adfb22a8f8a6b6c82102ab48f50b06cb4b81211f63f8d914423b4",
    ),
    (
        126,
        0x0009bf1e,
        7543,
        355,
        "b7c26ded4e9ff883a38ec33c06d9e1c524d5415c45a9e0e9f1e453962a7a2ae8",
    ),
    (
        127,
        0x0001ad63,
        7584,
        194,
        "a47119471ba157016ddc0607854fbe939f3aa61d5dcc5785330e8d1db4b38e8b",
    ),
    (
        130,
        0x00239951,
        7443,
        237,
        "8975fc87bc6369707803fba5148a63a4eaa48b12d7b7d92c421dcbb869046dab",
    ),
];
