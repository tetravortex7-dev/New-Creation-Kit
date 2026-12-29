use super::TypedFieldDifference;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GmstV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

impl GmstV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.data.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub fltv: TypedFieldDifference,
}

impl GlobV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.fltv.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FurnFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub pnam: TypedFieldDifference,
    pub fnam: TypedFieldDifference,
    pub mnam: TypedFieldDifference,
    pub wbdt: TypedFieldDifference,
}

impl FurnFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.pnam.is_different()
            || self.fnam.is_different()
            || self.mnam.is_different()
            || self.wbdt.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub snam: TypedFieldDifference,
    pub qnam: TypedFieldDifference,
}

impl ContFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.data.is_different()
            || self.snam.is_different()
            || self.qnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub pnam: TypedFieldDifference,
    pub snam: TypedFieldDifference,
    pub vnam: TypedFieldDifference,
    pub fnam: TypedFieldDifference,
}

impl ActiFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.pnam.is_different()
            || self.snam.is_different()
            || self.vnam.is_different()
            || self.fnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub snam: TypedFieldDifference,
    pub anam: TypedFieldDifference,
    pub fnam: TypedFieldDifference,
}

impl DoorFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.snam.is_different()
            || self.anam.is_different()
            || self.fnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub dnam: TypedFieldDifference,
}

pub type StatV131FieldDiffs = StatFieldDiffs;

impl StatFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.dnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiscFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

pub type MiscV131FieldDiffs = MiscFieldDiffs;

impl MiscFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.obnd.is_different() || self.data.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NpcFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub acbs: TypedFieldDifference,
    pub aidt: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub dnam: TypedFieldDifference,
}

pub type NpcV131FieldDiffs = NpcFieldDiffs;

impl NpcFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.acbs.is_different()
            || self.aidt.is_different()
            || self.data.is_different()
            || self.dnam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClasV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub full: TypedFieldDifference,
    pub desc: TypedFieldDifference,
    pub prps: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

impl ClasV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.full.is_different()
            || self.desc.is_different()
            || self.prps.is_different()
            || self.data.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaceV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub bod2: TypedFieldDifference,
    pub pnam: TypedFieldDifference,
    pub unam: TypedFieldDifference,
}

impl RaceV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.data.is_different()
            || self.bod2.is_different()
            || self.pnam.is_different()
            || self.unam.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactFieldDiffs {
    pub edid: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub crgr: TypedFieldDifference,
    pub vend: TypedFieldDifference,
    pub venc: TypedFieldDifference,
}

pub type FactV131FieldDiffs = FactFieldDiffs;
impl FactFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.data.is_different()
            || self.crgr.is_different()
            || self.vend.is_different()
            || self.venc.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvifV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub nam0: TypedFieldDifference,
    pub avfl: TypedFieldDifference,
    pub nam1: TypedFieldDifference,
}

impl AvifV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.nam0.is_different()
            || self.avfl.is_different()
            || self.nam1.is_different()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KywdV131FieldDiffs {
    pub edid: TypedFieldDifference,
    pub cnam: TypedFieldDifference,
    pub tnam: TypedFieldDifference,
}

impl KywdV131FieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.cnam.is_different() || self.tnam.is_different()
    }
}
