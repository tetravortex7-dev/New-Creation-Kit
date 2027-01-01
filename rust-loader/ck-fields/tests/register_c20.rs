use ck_fields::{build_glob_v131_edid_candidate as replace, GlobEdidError::*};

const OLD:&[u8;44]=b"GLOB\x14\0\0\0\0\0\0\0\x56\x34\x12\x02\xde\xad\xbe\xef\x83\0\x91\xaaEDID\x04\0Old\0FLTV\x04\0\0\0\0\x80";
const LONG:&[u8;48]=b"GLOB\x18\0\0\0\0\0\0\0\x56\x34\x12\x02\xde\xad\xbe\xef\x83\0\x91\xaaEDID\x08\0Long_42\0FLTV\x04\0\0\0\0\x80";
const SHORT:&[u8;42]=b"GLOB\x12\0\0\0\0\0\0\0\x56\x34\x12\x02\xde\xad\xbe\xef\x83\0\x91\xaaEDID\x02\0Z\0FLTV\x04\0\0\0\0\x80";
const SAME:&[u8;44]=b"GLOB\x14\0\0\0\0\0\0\0\x56\x34\x12\x02\xde\xad\xbe\xef\x83\0\x91\xaaEDID\x04\09_X\0FLTV\x04\0\0\0\0\x80";

fn exact(input: &[u8], name: &str, expected: &[u8]) {
    let prior = input.to_vec();
    assert_eq!(replace(input, name, expected.len() - 1), Err(OutputLimit));
    let out = replace(input, name, expected.len()).unwrap();
    assert_eq!(out, expected);
    assert_eq!(out.capacity(), expected.len());
    assert_eq!(&out[8..28], &prior[8..28]);
    assert_eq!(&out[out.len() - 10..], &prior[prior.len() - 10..]);
    assert_eq!(input, prior);
}

#[test]
fn grow_shrink_equal_and_noop_literal_images() {
    exact(OLD, "Long_42", LONG);
    exact(LONG, "Z", SHORT);
    exact(OLD, "9_X", SAME);
    exact(OLD, "Old", OLD);
}

#[test]
fn maximum_and_minimum_sizes_in_both_directions() {
    let name = "A".repeat(255);
    let mut max =
        b"GLOB\x10\x01\0\0\0\0\0\0\x56\x34\x12\x02\xde\xad\xbe\xef\x83\0\x91\xaaEDID\0\x01"
            .to_vec();
    max.extend([b'A'; 255]);
    max.extend(b"\0FLTV\x04\0\0\0\0\x80");
    assert_eq!(max.len(), 296);
    exact(SHORT, &name, &max);
    exact(&max, "Z", SHORT);
    assert_eq!(replace(&max, "Z", 0), Err(OutputLimit));
    assert_eq!(replace(SHORT, &name, usize::MAX).unwrap(), max);
}

#[test]
fn raw_float_and_owner_bytes_are_never_reencoded() {
    for bits in [0u32, 0x80000000, 1, 0x7fc01234, 0xff800000, 0x41400000] {
        let mut src = *OLD;
        let mut dst = *LONG;
        src[40..].copy_from_slice(&bits.to_le_bytes());
        dst[44..].copy_from_slice(&bits.to_le_bytes());
        src[12..16].copy_from_slice(&[0, 8, 0, 0]);
        dst[12..16].copy_from_slice(&[0, 8, 0, 0]);
        exact(&src, "Long_42", &dst);
    }
}

#[test]
fn invalid_replacement_alphabet_and_length() {
    for name in [
        "",
        "A\0",
        "A\0B",
        "A B",
        "A.B",
        "é",
        "A-B",
        "\n",
        &"a".repeat(256),
    ] {
        let src = *OLD;
        assert_eq!(replace(&src, name, usize::MAX), Err(InvalidReplacement));
        assert_eq!(&src, OLD);
    }
}

fn framed(body: &[u8]) -> Vec<u8> {
    let mut record = OLD[..24].to_vec();
    record[4..8].copy_from_slice(&(body.len() as u32).to_le_bytes());
    record.extend(body);
    record
}

#[test]
fn source_identifier_must_be_bounded_and_singly_terminated() {
    for text in [
        b"".as_slice(),
        b"\0",
        b"A\0B\0",
        b"A\0\0",
        b"Old",
        b"\xff\0",
        b"A-\0",
        b" \0",
    ] {
        let mut body = b"EDID".to_vec();
        body.extend((text.len() as u16).to_le_bytes());
        body.extend(text);
        body.extend(&OLD[34..]);
        let src = framed(&body);
        assert_eq!(replace(&src, "A", 296), Err(InvalidSourceEdid));
        assert_eq!(src, framed(&body));
    }
    let mut body = b"EDID\x01\x01".to_vec();
    body.extend([b'A'; 256]);
    body.push(0);
    body.extend(&OLD[34..]);
    assert_eq!(replace(&framed(&body), "A", 296), Err(InvalidLayout));
}

#[test]
fn wrong_signature_version_or_any_flags() {
    for (at, byte) in [
        (0, b'A'),
        (20, 130),
        (20, 132),
        (21, 1),
        (8, 32),
        (10, 4),
        (11, 128),
        (8, 1),
    ] {
        let mut src = *OLD;
        src[at] = byte;
        let prior = src;
        assert_eq!(replace(&src, "Z", 296), Err(UnsupportedHeader));
        assert_eq!(src, prior);
    }
}

#[test]
fn strict_two_short_fields_only() {
    let id = &OLD[24..34];
    let value = &OLD[34..];
    let other = b"ZZZZ\x01\0\xff".as_slice();
    let marker = b"XXXX\x04\0\x04\0\0\0".as_slice();
    for parts in [
        vec![],
        vec![id],
        vec![value],
        vec![value, id],
        vec![id, id, value],
        vec![id, value, value],
        vec![id, other, value],
        vec![other, value],
        vec![id, other],
        vec![id, value, other],
        vec![marker, id, value],
        vec![id, marker, value],
        vec![id, value, b"\0"],
        vec![id, b"FLTV\x03\0abc"],
        vec![id, b"FLTV\x05\0abcde"],
    ] {
        let src = framed(&parts.concat());
        let prior = src.clone();
        assert_eq!(replace(&src, "Z", 296), Err(InvalidLayout));
        assert_eq!(src, prior);
    }
}

#[test]
fn truncation_trailing_data_and_declared_lengths() {
    for n in 0..OLD.len() {
        assert_eq!(replace(&OLD[..n], "A", 296), Err(InvalidLayout));
        if n >= 24 {
            assert!(replace(&framed(&OLD[24..n]), "A", 296).is_err());
        }
    }
    for at in [4, 7, 28, 29, 38, 39] {
        let mut bad = *OLD;
        bad[at] = 255;
        assert_eq!(replace(&bad, "A", 296), Err(InvalidLayout));
    }
    assert_eq!(
        replace(&[OLD.as_slice(), b"x"].concat(), "A", 296),
        Err(InvalidLayout)
    );
}
