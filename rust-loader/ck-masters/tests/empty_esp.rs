use ck_format::{verify_roundtrip, Limits, SubrecordPolicy};
use ck_masters::empty_esp::{EmptyEsp, Error, Identity, Master};
use ck_masters::extract_plugin_metadata_from_bytes;

fn request<'a>(masters: &'a [Master<'a>]) -> EmptyEsp<'a> {
    EmptyEsp {
        destination: "New.EsP",
        internal_version: 131,
        version_bits: 0x3f80_0000,
        next_form_id: 0x800,
        masters,
    }
}

fn reopen(input: EmptyEsp<'_>, expected: &[u8]) {
    let size = expected.len();
    assert_eq!(
        input.serialize(size - 1),
        Err(Error::OutputLimit {
            required: size,
            limit: size - 1
        })
    );
    let bytes = input.serialize(size).unwrap();
    assert_eq!(bytes, expected);
    assert_eq!(input.serialize(usize::MAX).unwrap(), bytes);
    let limits = Limits::load_lab_default();
    let summary = verify_roundtrip(&bytes, limits, SubrecordPolicy::Strict)
        .unwrap()
        .summary;
    assert_eq!((summary.record_count, summary.group_count), (1, 0));
    let meta = extract_plugin_metadata_from_bytes(&bytes, limits).unwrap();
    assert_eq!(meta.header, summary.tes4.header);
    assert_eq!(meta.hedr, summary.tes4.hedr);
    assert_eq!(meta.flags.raw, 0);
    assert_eq!(meta.header.internal_version, 131);
    assert_eq!(meta.hedr.version_bits, 0x3f80_0000);
    assert_eq!(meta.hedr.next_form_id, 0x800);
    assert_eq!(meta.hedr.num_records, 0);
    assert_eq!(meta.subrecord_count, 1 + input.masters.len() * 2);
    assert_eq!(meta.masters.len(), input.masters.len());
    for (index, (parsed, original)) in meta.masters.iter().zip(input.masters).enumerate() {
        assert_eq!(parsed.mast_index, index);
        assert_eq!(parsed.subrecord_index, index * 2 + 1);
        assert_eq!(
            parsed.raw_name.without_single_trailing_nul(),
            Some(original.name.as_bytes())
        );
        let data = parsed.data.unwrap();
        assert_eq!(data.subrecord_index, index * 2 + 2);
        assert_eq!(data.value, original.data);
    }
}

#[test]
fn minimal_header_golden() {
    reopen(
        request(&[]),
        b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0\
        HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0",
    );
}

#[test]
fn ordered_pairs_golden() {
    let masters = [
        Master {
            name: "Z.ESm",
            data: 0x0123_4567_89ab_cdef,
        },
        Master {
            name: "a.esl",
            data: u64::MAX,
        },
        Master {
            name: "B.esp",
            data: 0,
        },
    ];
    reopen(
        request(&masters),
        b"TES4\x60\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0\
        HEDR\x0c\0\0\0\x80\x3f\0\0\0\0\0\x08\0\0\
        MAST\x06\0Z.ESm\0DATA\x08\0\xef\xcd\xab\x89\x67\x45\x23\x01\
        MAST\x06\0a.esl\0DATA\x08\0\xff\xff\xff\xff\xff\xff\xff\xff\
        MAST\x06\0B.esp\0DATA\x08\0\0\0\0\0\0\0\0\0",
    );
}

#[test]
fn only_evidenced_empty_profile() {
    let input = request(&[]);
    for internal_version in [0, 130, 132, u16::MAX] {
        assert_eq!(
            EmptyEsp {
                internal_version,
                ..input
            }
            .serialize(42),
            Err(Error::UnsupportedInternalVersion)
        );
    }
    for version_bits in [0, 0x3f7f_ffff, 0x3f80_0001, 0x7f80_0000, 0x7fc0_1234] {
        assert_eq!(
            EmptyEsp {
                version_bits,
                ..input
            }
            .serialize(42),
            Err(Error::UnsupportedHedrVersion)
        );
    }
    for next_form_id in [0, 0x7ff, 0x801, u32::MAX] {
        assert_eq!(
            EmptyEsp {
                next_form_id,
                ..input
            }
            .serialize(42),
            Err(Error::UnsupportedNextFormId)
        );
    }
}

#[test]
fn invalid_identities_are_never_normalized() {
    for name in [
        "", ".esp", "a", "a.", "a/b.esp", "a\\b.esp", "C:a.esp", "a\0.esp", "a.esm\0", "Å.esp",
        "a\t.esp",
    ] {
        assert!(matches!(
            EmptyEsp {
                destination: name,
                ..request(&[])
            }
            .serialize(100),
            Err(Error::InvalidName(Identity::Destination, _))
        ));
        assert!(matches!(
            request(&[Master { name, data: 1 }]).serialize(100),
            Err(Error::InvalidName(Identity::Master(0), _))
        ));
    }
    for name in ["a.esm", "a.ESL", "a.bin", "a.esp "] {
        assert_eq!(
            EmptyEsp {
                destination: name,
                ..request(&[])
            }
            .serialize(100),
            Err(Error::UnsupportedExtension(Identity::Destination))
        );
    }
    assert_eq!(
        request(&[Master {
            name: "a.bin",
            data: 1
        }])
        .serialize(100),
        Err(Error::UnsupportedExtension(Identity::Master(0)))
    );
    for name in [" .esp", ".a.esp", "a..esp", "a .esp", "a*.esp", "a?.esp"] {
        assert_eq!(
            EmptyEsp {
                destination: name,
                ..request(&[])
            }
            .serialize(100),
            Err(Error::AmbiguousName(Identity::Destination))
        );
        assert_eq!(
            request(&[Master { name, data: 1 }]).serialize(100),
            Err(Error::AmbiguousName(Identity::Master(0)))
        );
    }
}

#[test]
fn collisions_precede_output_reservation() {
    let first = Master {
        name: "A.esm",
        data: 1,
    };
    for name in ["A.esm", "a.ESM"] {
        assert_eq!(
            request(&[first, Master { name, data: 2 }]).serialize(0),
            Err(Error::DuplicateMaster {
                first: 0,
                duplicate: 1
            })
        );
    }
    for name in ["New.EsP", "NEW.esp"] {
        assert_eq!(
            request(&[first, Master { name, data: 2 }]).serialize(0),
            Err(Error::SelfMaster(1))
        );
    }
}

#[test]
fn count_name_and_output_maxima() {
    let names: Vec<_> = (0..254).map(|i| format!("{i:0251}.esm")).collect();
    let masters: Vec<_> = names.iter().map(|name| Master { name, data: 0 }).collect();
    let destination = format!("{}.esp", "X".repeat(251));
    let input = EmptyEsp {
        destination: &destination,
        ..request(&masters[..253])
    };
    let bytes = input.serialize(69870).unwrap();
    assert_eq!(bytes.len(), 69870);
    let meta = extract_plugin_metadata_from_bytes(&bytes, Limits::load_lab_default()).unwrap();
    assert_eq!(meta.masters.len(), 253);
    assert_eq!(meta.masters[252].raw_short_len, 256);
    assert_eq!(
        input.serialize(69869),
        Err(Error::OutputLimit {
            required: 69870,
            limit: 69869
        })
    );
    assert_eq!(
        request(&masters).serialize(usize::MAX),
        Err(Error::TooManyMasters)
    );
    let long = format!("X{destination}");
    assert_eq!(
        EmptyEsp {
            destination: &long,
            ..input
        }
        .serialize(usize::MAX),
        Err(Error::NameTooLong(Identity::Destination))
    );
    for name in [&long, &"X".repeat(65535)] {
        assert_eq!(
            request(&[Master { name, data: 0 }]).serialize(usize::MAX),
            Err(Error::NameTooLong(Identity::Master(0)))
        );
    }
}
