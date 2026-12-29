use crate::typed_inspect::{check_result_budget, result_budget_error};
use crate::{
    TypedEditorId, TypedFieldFraming, TypedInspectError, TypedInspectErrorKind, TypedRawU32,
};
use ck_format::FourCc;

pub const FOURCC_RACE: FourCc = FourCc(*b"RACE");
pub const FOURCC_BOD2: FourCc = FourCc(*b"BOD2");
pub const FOURCC_PNAM: FourCc = FourCc(*b"PNAM");
pub const FOURCC_UNAM: FourCc = FourCc(*b"UNAM");
pub const RACE_DATA_BYTES: usize = 200;
pub const MAX_TYPED_RACE_BODY_BYTES: u64 = 2 << 20;
pub const MAX_TYPED_RACE_SUBRECORDS: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceData {
    pub framing: TypedFieldFraming,
    raw_bytes: Box<[u8; RACE_DATA_BYTES]>,
}

impl RaceData {
    pub const fn allocated_bytes(&self) -> usize {
        RACE_DATA_BYTES
    }

    pub fn raw_bytes(&self) -> &[u8; RACE_DATA_BYTES] {
        &self.raw_bytes
    }

    pub(crate) fn check_width(
        framing: TypedFieldFraming,
        bytes: &[u8],
        offset: u64,
    ) -> Result<(), TypedInspectError> {
        if bytes.len() != RACE_DATA_BYTES {
            return Err(TypedInspectError::new(
                TypedInspectErrorKind::WrongFieldWidth {
                    tag: framing.tag,
                    subrecord_index: framing.subrecord_index,
                    expected: RACE_DATA_BYTES as u64,
                    actual: framing.data_len,
                    offset,
                },
                format!(
                    "DATA subrecord width {} bytes does not match verified {}-byte RACE framing",
                    framing.data_len, RACE_DATA_BYTES
                ),
            ));
        }
        Ok(())
    }

    pub(crate) fn decode(
        framing: TypedFieldFraming,
        bytes: &[u8],
        offset: u64,
        used: usize,
        limit: usize,
    ) -> Result<Self, TypedInspectError> {
        Self::check_width(framing, bytes, offset)?;
        let requested = used.saturating_add(RACE_DATA_BYTES);
        check_result_budget(requested, limit)?;
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(RACE_DATA_BYTES)
            .map_err(|_| result_budget_error(requested, limit))?;
        check_result_budget(used.saturating_add(owned.capacity()), limit)?;
        owned.extend_from_slice(bytes);
        let raw_bytes: Box<[u8; RACE_DATA_BYTES]> = owned
            .into_boxed_slice()
            .try_into()
            .map_err(|_| result_budget_error(requested, limit))?;
        Ok(Self { framing, raw_bytes })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceV131Fields {
    pub edid: Option<TypedEditorId>,
    pub data: Option<RaceData>,
    pub bod2: Option<TypedRawU32>,
    pub pnam: Option<TypedRawU32>,
    pub unam: Option<TypedRawU32>,
}
