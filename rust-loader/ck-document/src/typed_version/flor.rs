use super::TypedFieldDifference;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlorFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub pnam: TypedFieldDifference,
    pub fnam: TypedFieldDifference,
    pub pfig: TypedFieldDifference,
    pub snam: TypedFieldDifference,
}

impl FlorFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.pnam.is_different()
            || self.fnam.is_different()
            || self.pfig.is_different()
            || self.snam.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlorVersionDiff {
    pub fields: FlorFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}
