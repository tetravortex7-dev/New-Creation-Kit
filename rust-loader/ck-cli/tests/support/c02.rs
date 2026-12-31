pub const EXPECTED: &[u8; 116] = b"TES4\x12\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83\0\0\0\
HEDR\x0c\0\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0\
GRUP\x4a\0\0\0GLOB\0\0\0\0\0\0\0\0\0\0\0\0\
GLOB\x1a\0\0\0\0\0\0\0\0\x08\0\0\0\0\0\0\x83\0\0\0\
EDID\x0a\0C02_Probe\0FLTV\x04\0\0\0\x54\xc1";

pub const DETAILS: &str = "tes4_size=18 tes4_id=00000000 tes4_version=131 hedr_bits=3F800000 hedr_count=2 next_form_id=00000801 group_offset=42 group_size=74 group_type=0 group_label_hex=474C4F42";

pub const CORRUPTIONS: [(usize, u32, &str); 5] = [
    (4, 93, "TruncatedPayload, offset: 0,"),
    (46, 23, "MalformedGroupSize, offset: 42,"),
    (46, 73, "RecordExceedsParent, offset: 66,"),
    (46, 75, "TruncatedGroup, offset: 42,"),
    (70, 27, "TruncatedPayload, offset: 66,"),
];

pub const TYPED: [&str; 5] = [
    "cmd=inspect-typed status=ok generation=1 edit_sequence=0 row=0 form=probe.esp:000800 class=regular type=GLOB scope=NativeOnly(GLOB:v131) winner=ActiveWinner winner_plugin=probe.esp winner_localized=false raw_id=00000800 internal_version=131 flags=00000000 compressed=false record_seq=1 header_offset=66 payload_len=26 versions=1 read_only=true coverage=partial_observed_framing",
    "cmd=typed_meta decoded_bytes=26 total_subrecords=2 opaque_fields=0 opaque_truncated=false",
    "cmd=typed_glob edid_present=true fltv_present=true",
    "cmd=typed_field tag=EDID index=0 space=file offset=96 len=10 extended=false nul_terminated=true interior_nul=false utf8_valid=true text=\"C02_Probe\"",
    "cmd=typed_field tag=FLTV index=1 space=file offset=112 len=4 extended=false raw_bits=C1540000 f32_view=-13.25",
];
