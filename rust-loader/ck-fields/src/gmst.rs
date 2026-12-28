use crate::{TypedEditorId, TypedFieldFraming, TypedFloatBits, TypedRawU32};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmstV131Fields {
    pub edid: Option<TypedEditorId>,
    pub data: Option<GmstData>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GmstData {
    Float(TypedFloatBits),
    IntegerI(TypedRawU32),
    IntegerU(TypedRawU32),
    LocalizedStringId(TypedRawU32),
    Unsupported {
        framing: TypedFieldFraming,
        raw: Vec<u8>,
    },
}

impl GmstData {
    pub fn same_value(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Float(a), Self::Float(b)) => a.raw_bits() == b.raw_bits(),
            (Self::LocalizedStringId(a), Self::LocalizedStringId(b))
            | (Self::IntegerI(a), Self::IntegerI(b))
            | (Self::IntegerU(a), Self::IntegerU(b)) => a.raw_u32() == b.raw_u32(),
            (Self::Unsupported { raw: a, .. }, Self::Unsupported { raw: b, .. }) => a == b,
            _ => false,
        }
    }
}
