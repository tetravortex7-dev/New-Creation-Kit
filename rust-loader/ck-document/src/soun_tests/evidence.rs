pub const HEADER: u64 = 2668846;
pub type LegacyAnchor = (
    u16,
    u32,
    u64,
    u64,
    usize,
    &'static str,
    &'static [(usize, usize)],
);
pub const LEGACY_ANCHORS: &[LegacyAnchor] = &[
    (
        57,
        0x0003ec20,
        10554,
        2686122,
        64,
        "3e54b0b1f5c19e2cd64770fa7bad5d0db84ad175070935df4de86e3ac56102cb",
        &[(6, 30), (42, 12), (60, 4)],
    ),
    (
        112,
        0x0003fba1,
        10454,
        2676831,
        52,
        "4fc4ef9f1a8efb62d36df3997b17fafeb9ed7011ff7e20e12b197a02a0c0f075",
        &[(6, 18), (30, 12), (48, 4)],
    ),
    (
        112,
        0x0003fba9,
        10452,
        2676623,
        80,
        "e211a218c54aeda94042a28af38f3e6c1449b8be95a63604d6c7fb7dbc855b0c",
        &[(6, 32), (44, 12), (62, 4), (72, 8)],
    ),
    (
        113,
        0x000422c1,
        10451,
        2676513,
        86,
        "e12bea95d8db51a1151a41362625b647787e0978b2e795539a68d5ab85232a77",
        &[(6, 37), (49, 12), (67, 4), (77, 9)],
    ),
    (
        126,
        0x001f2671,
        10394,
        2670846,
        70,
        "124de3df3f1a6ccca0655feeed69ac8dc9d339490aad8e71483af4303c8f4808",
        &[(6, 36), (48, 12), (66, 4)],
    ),
    (
        126,
        0x001ef467,
        10402,
        2671601,
        85,
        "90a55c3b47b5a22fff863a2ec3f6151397df56ee1ef52a2d8900d2e0dd85a0b9",
        &[(6, 36), (48, 12), (66, 4), (76, 9)],
    ),
    (
        130,
        0x00238ef1,
        10350,
        2666381,
        83,
        "84fff489e6fc36094c20034f0af21899332ea1b44815a14fd5e48592cfe05486",
        &[(6, 34), (46, 12), (64, 4), (74, 9)],
    ),
];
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
    let fields = framing(body, HEADER, 131);
    assert_eq!(
        fields.iter().map(|f| f.0).collect::<Vec<_>>(),
        ["EDID", "OBND", "SDSC", "REPT"]
    );
    fields
}

pub fn framing(body: &[u8], header: u64, version: u16) -> Vec<(&str, u64, &[u8])> {
    let mut offset = 0;
    let mut fields = Vec::new();
    while offset < body.len() {
        let tag = std::str::from_utf8(&body[offset..offset + 4]).unwrap();
        let len = u16::from_le_bytes(body[offset + 4..offset + 6].try_into().unwrap()) as usize;
        offset += 6;
        let b = &body[offset..offset + len];
        match tag {
            "OBND" => assert_eq!(len, 12),
            "REPT" => match version {
                112 => assert_eq!(len, 8),
                113 | 116 | 118 | 126 | 127 | 128 | 129 | 130 | 131 => assert_eq!(len, 9),
                _ => panic!(),
            },
            "SDSC" => assert_eq!(len, 4),
            "EDID" => {
                assert!(matches!(b.split_last(),Some((&0,t)) if !t.contains(&0)))
            }
            _ => panic!(),
        }
        fields.push((tag, header + 24 + offset as u64, b));
        offset += len;
    }
    let tags: Vec<&str> = fields.iter().map(|f| f.0).collect();
    if version == 113 {
        assert_eq!(tags, ["EDID", "OBND", "SDSC", "REPT"]);
    } else {
        assert!(tags == ["EDID", "OBND", "SDSC"] || tags == ["EDID", "OBND", "SDSC", "REPT"]);
    }
    fields
}
