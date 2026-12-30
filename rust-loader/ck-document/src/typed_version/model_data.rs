use super::{TypedFieldDifference, TypedVersionCompareOutcome};
pub type MsttFieldDiffs = GrasFieldDiffs;
pub type MsttVersionDiff = GrasVersionDiff;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SndrFieldDiffs {
    pub edid: TypedFieldDifference,
    pub cnam: TypedFieldDifference,
    pub gnam: TypedFieldDifference,
    pub onam: TypedFieldDifference,
    pub lnam: TypedFieldDifference,
}

impl SndrFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.cnam.is_different()
            || self.gnam.is_different()
            || self.onam.is_different()
            || self.lnam.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SndrVersionDiff {
    pub fields: SndrFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SounFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub sdsc: TypedFieldDifference,
    pub rept: TypedFieldDifference,
}

impl SounFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.sdsc.is_different()
            || self.rept.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SounVersionDiff {
    pub fields: SounFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddnFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub modt: TypedFieldDifference,
    pub data: TypedFieldDifference,
    pub snam: TypedFieldDifference,
    pub lnam: TypedFieldDifference,
    pub dnam: TypedFieldDifference,
}

impl AddnFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.modt.is_different()
            || self.data.is_different()
            || self.snam.is_different()
            || self.lnam.is_different()
            || self.dnam.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddnVersionDiff {
    pub fields: AddnFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TxstFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub tx00: TypedFieldDifference,
    pub tx01: TypedFieldDifference,
    pub tx02: TypedFieldDifference,
    pub tx03: TypedFieldDifference,
    pub tx04: TypedFieldDifference,
    pub tx05: TypedFieldDifference,
    pub tx07: TypedFieldDifference,
    pub dodt: TypedFieldDifference,
    pub dnam: TypedFieldDifference,
    pub mnam: TypedFieldDifference,
}

impl TxstFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.tx00.is_different()
            || self.tx01.is_different()
            || self.tx02.is_different()
            || self.tx03.is_different()
            || self.tx04.is_different()
            || self.tx05.is_different()
            || self.tx07.is_different()
            || self.dodt.is_different()
            || self.dnam.is_different()
            || self.mnam.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxstVersionDiff {
    pub fields: TxstFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub modt: TypedFieldDifference,
    pub pfpc: TypedFieldDifference,
    pub cnam: TypedFieldDifference,
}

impl TreeFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.modt.is_different()
            || self.pfpc.is_different()
            || self.cnam.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeVersionDiff {
    pub fields: TreeFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebrFieldDiffs {
    pub edid: TypedFieldDifference,
    pub pairs: TypedFieldDifference,
}

impl DebrFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different() || self.pairs.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebrVersionDiff {
    pub fields: DebrFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScolFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub pairs: TypedFieldDifference,
}

impl ScolFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.pairs.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScolVersionDiff {
    pub fields: ScolFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrasFieldDiffs {
    pub edid: TypedFieldDifference,
    pub obnd: TypedFieldDifference,
    pub modl: TypedFieldDifference,
    pub data: TypedFieldDifference,
}

impl GrasFieldDiffs {
    pub const fn any_known_field_different(self) -> bool {
        self.edid.is_different()
            || self.obnd.is_different()
            || self.modl.is_different()
            || self.data.is_different()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrasVersionDiff {
    pub fields: GrasFieldDiffs,
    pub any_known_field_different: bool,
    pub left_opaque_fields: usize,
    pub right_opaque_fields: usize,
    pub opaque_fields_compared: bool,
}

use super::{Error, ResultBudget, TypedVersionPayload};
use std::mem::size_of;

pub(super) fn compare(
    left: &TypedVersionPayload,
    right: &TypedVersionPayload,
    budget: &mut ResultBudget,
) -> Result<Option<TypedVersionCompareOutcome>, Error> {
    use TypedVersionPayload::{
        AddnLegacy, AddnV131, DebrV131, GrasV131, MsttLegacy, MsttV131, SndrLegacy, SndrV131,
        SounLegacy, SounV131, TreeV126, TxstLegacy, TxstV131,
    };
    if let (
        SndrV131 {
            fields: l,
            total_opaque_fields: lo,
            ..
        }
        | SndrLegacy {
            fields: l,
            total_opaque_fields: lo,
            ..
        },
        SndrV131 {
            fields: r,
            total_opaque_fields: ro,
            ..
        }
        | SndrLegacy {
            fields: r,
            total_opaque_fields: ro,
            ..
        },
    ) = (left, right)
    {
        budget.charge(size_of::<SndrVersionDiff>())?;
        let compare = |tag| super::compare::diff_value(l.raw(tag), r.raw(tag));
        let fields = SndrFieldDiffs {
            edid: compare(b"EDID"),
            cnam: compare(b"CNAM"),
            gnam: compare(b"GNAM"),
            onam: compare(b"ONAM"),
            lnam: compare(b"LNAM"),
        };
        let variant = if matches!((left, right), (SndrV131 { .. }, SndrV131 { .. })) {
            TypedVersionCompareOutcome::SndrV131
        } else {
            TypedVersionCompareOutcome::SndrLegacy
        };
        return Ok(Some(variant(Box::new(SndrVersionDiff {
            fields,
            any_known_field_different: fields.any_known_field_different(),
            left_opaque_fields: *lo,
            right_opaque_fields: *ro,
            opaque_fields_compared: false,
        }))));
    }
    if let (
        SounV131 { fields: l, .. } | SounLegacy { fields: l, .. },
        SounV131 { fields: r, .. } | SounLegacy { fields: r, .. },
    ) = (left, right)
    {
        budget.charge(size_of::<SounVersionDiff>())?;
        let compare = |tag| super::compare::diff_value(l.raw(tag), r.raw(tag));
        let fields = SounFieldDiffs {
            edid: compare(b"EDID"),
            obnd: compare(b"OBND"),
            sdsc: compare(b"SDSC"),
            rept: compare(b"REPT"),
        };
        let variant = if matches!((left, right), (SounV131 { .. }, SounV131 { .. })) {
            TypedVersionCompareOutcome::SounV131
        } else {
            TypedVersionCompareOutcome::SounLegacy
        };
        return Ok(Some(variant(Box::new(SounVersionDiff {
            fields,
            any_known_field_different: fields.any_known_field_different(),
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }))));
    }
    if let (
        AddnV131 { fields: l, .. } | AddnLegacy { fields: l, .. },
        AddnV131 { fields: r, .. } | AddnLegacy { fields: r, .. },
    ) = (left, right)
    {
        budget.charge(size_of::<AddnVersionDiff>())?;
        let compare = |tag| super::compare::diff_value(l.raw(tag), r.raw(tag));
        let fields = AddnFieldDiffs {
            edid: compare(b"EDID"),
            obnd: compare(b"OBND"),
            modl: compare(b"MODL"),
            modt: compare(b"MODT"),
            data: compare(b"DATA"),
            snam: compare(b"SNAM"),
            lnam: compare(b"LNAM"),
            dnam: compare(b"DNAM"),
        };
        let variant = if matches!((left, right), (AddnV131 { .. }, AddnV131 { .. })) {
            TypedVersionCompareOutcome::AddnV131
        } else {
            TypedVersionCompareOutcome::AddnLegacy
        };
        return Ok(Some(variant(Box::new(AddnVersionDiff {
            fields,
            any_known_field_different: fields.any_known_field_different(),
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }))));
    }
    if let (
        TxstV131 { fields: l, .. } | TxstLegacy { fields: l, .. },
        TxstV131 { fields: r, .. } | TxstLegacy { fields: r, .. },
    ) = (left, right)
    {
        budget.charge(size_of::<TxstVersionDiff>())?;
        let compare = |tag| super::compare::diff_value(l.raw(tag), r.raw(tag));
        let fields = TxstFieldDiffs {
            edid: compare(b"EDID"),
            obnd: compare(b"OBND"),
            tx00: compare(b"TX00"),
            tx01: compare(b"TX01"),
            tx02: compare(b"TX02"),
            tx03: compare(b"TX03"),
            tx04: compare(b"TX04"),
            tx05: compare(b"TX05"),
            tx07: compare(b"TX07"),
            dodt: compare(b"DODT"),
            dnam: compare(b"DNAM"),
            mnam: compare(b"MNAM"),
        };
        let variant = if matches!((left, right), (TxstV131 { .. }, TxstV131 { .. })) {
            TypedVersionCompareOutcome::TxstV131
        } else {
            TypedVersionCompareOutcome::TxstLegacy
        };
        return Ok(Some(variant(Box::new(TxstVersionDiff {
            fields,
            any_known_field_different: fields.any_known_field_different(),
            left_opaque_fields: 0,
            right_opaque_fields: 0,
            opaque_fields_compared: false,
        }))));
    }
    if let (TreeV126 { fields: l, .. }, TreeV126 { fields: r, .. }) = (left, right) {
        budget.charge(size_of::<TreeVersionDiff>())?;
        let raw = |a: &[u8], b: &[u8]| {
            if a == b {
                TypedFieldDifference::Same
            } else {
                TypedFieldDifference::DifferentValue
            }
        };
        let fields = TreeFieldDiffs {
            edid: raw(l.edid().raw_bytes(), r.edid().raw_bytes()),
            obnd: raw(l.obnd().raw_bytes(), r.obnd().raw_bytes()),
            modl: raw(l.modl().raw_bytes(), r.modl().raw_bytes()),
            modt: raw(l.modt().raw_bytes(), r.modt().raw_bytes()),
            pfpc: raw(l.pfpc().raw_bytes(), r.pfpc().raw_bytes()),
            cnam: raw(l.cnam().raw_bytes(), r.cnam().raw_bytes()),
        };
        return Ok(Some(TypedVersionCompareOutcome::TreeV126(Box::new(
            TreeVersionDiff {
                fields,
                any_known_field_different: fields.any_known_field_different(),
                left_opaque_fields: 0,
                right_opaque_fields: 0,
                opaque_fields_compared: false,
            },
        ))));
    }
    if let (
        DebrV131 {
            fields: l,
            total_opaque_fields: lo,
            ..
        },
        DebrV131 {
            fields: r,
            total_opaque_fields: ro,
            ..
        },
    ) = (left, right)
    {
        let diff = compare_debr(l, r, *lo, *ro, budget)?;
        return Ok(Some(TypedVersionCompareOutcome::DebrV131(diff)));
    }
    if let (Some((l, lo)), Some((r, ro))) = (scol_parts(left), scol_parts(right)) {
        let diff = compare_scol(l, r, lo, ro, budget)?;
        return Ok(Some(
            if matches!(
                (left, right),
                (
                    TypedVersionPayload::ScolV131 { .. },
                    TypedVersionPayload::ScolV131 { .. }
                )
            ) {
                TypedVersionCompareOutcome::ScolV131(diff)
            } else {
                TypedVersionCompareOutcome::ScolLegacy(diff)
            },
        ));
    }
    Ok(Some(match (left, right) {
        (
            GrasV131 {
                fields: l,
                total_opaque_fields: lo,
                ..
            },
            GrasV131 {
                fields: r,
                total_opaque_fields: ro,
                ..
            },
        ) => TypedVersionCompareOutcome::GrasV131(compare_fields(l, r, *lo, *ro, budget)?),
        (
            MsttV131 {
                fields: l,
                total_opaque_fields: lo,
                ..
            },
            MsttV131 {
                fields: r,
                total_opaque_fields: ro,
                ..
            },
        ) => TypedVersionCompareOutcome::MsttV131(compare_fields(l, r, *lo, *ro, budget)?),
        (
            MsttV131 {
                fields: l,
                total_opaque_fields: lo,
                ..
            }
            | MsttLegacy {
                fields: l,
                total_opaque_fields: lo,
                ..
            },
            MsttV131 {
                fields: r,
                total_opaque_fields: ro,
                ..
            }
            | MsttLegacy {
                fields: r,
                total_opaque_fields: ro,
                ..
            },
        ) => TypedVersionCompareOutcome::MsttLegacy(compare_fields(l, r, *lo, *ro, budget)?),
        _ => return Ok(None),
    }))
}
fn compare_fields<const N: usize>(
    l: &ck_fields::ModelFields<N>,
    r: &ck_fields::ModelFields<N>,
    lo: usize,
    ro: usize,
    budget: &mut ResultBudget,
) -> Result<Box<GrasVersionDiff>, Error> {
    budget.charge(size_of::<GrasVersionDiff>())?;
    let raw = |a: &[u8], b: &[u8]| {
        if a == b {
            TypedFieldDifference::Same
        } else {
            TypedFieldDifference::DifferentValue
        }
    };
    let fields = GrasFieldDiffs {
        edid: raw(l.edid().raw_bytes(), r.edid().raw_bytes()),
        obnd: raw(l.obnd().raw_bytes(), r.obnd().raw_bytes()),
        modl: raw(l.modl().raw_bytes(), r.modl().raw_bytes()),
        data: raw(l.data().raw_bytes(), r.data().raw_bytes()),
    };
    Ok(Box::new(GrasVersionDiff {
        fields,
        any_known_field_different: fields.any_known_field_different(),
        left_opaque_fields: lo,
        right_opaque_fields: ro,
        opaque_fields_compared: false,
    }))
}

fn scol_parts(payload: &TypedVersionPayload) -> Option<(&ck_fields::ScolFields, usize)> {
    match payload {
        TypedVersionPayload::ScolV131 {
            fields,
            total_opaque_fields,
            ..
        } => Some((fields.as_fields(), *total_opaque_fields)),
        TypedVersionPayload::ScolLegacy {
            fields,
            total_opaque_fields,
            ..
        } => Some((fields, *total_opaque_fields)),
        _ => None,
    }
}
fn compare_scol(
    l: &ck_fields::ScolFields,
    r: &ck_fields::ScolFields,
    lo: usize,
    ro: usize,
    budget: &mut ResultBudget,
) -> Result<Box<ScolVersionDiff>, Error> {
    budget.charge(size_of::<ScolVersionDiff>())?;
    let raw = |a: &[u8], b: &[u8]| {
        if a == b {
            TypedFieldDifference::Same
        } else {
            TypedFieldDifference::DifferentValue
        }
    };
    let fields = ScolFieldDiffs {
        edid: raw(l.edid().raw_bytes(), r.edid().raw_bytes()),
        obnd: raw(l.obnd().raw_bytes(), r.obnd().raw_bytes()),
        modl: super::compare::diff_value(
            l.modl().map(|m| m.raw_bytes()),
            r.modl().map(|m| m.raw_bytes()),
        ),
        pairs: if l
            .pairs()
            .iter()
            .map(pair_bytes)
            .eq(r.pairs().iter().map(pair_bytes))
        {
            TypedFieldDifference::Same
        } else {
            TypedFieldDifference::DifferentValue
        },
    };
    Ok(Box::new(ScolVersionDiff {
        fields,
        any_known_field_different: fields.any_known_field_different(),
        left_opaque_fields: lo,
        right_opaque_fields: ro,
        opaque_fields_compared: false,
    }))
}
fn pair_bytes(p: &ck_fields::ScolPair) -> (&[u8], &[u8]) {
    (p.onam.raw_bytes(), p.data.raw_bytes())
}

fn compare_debr(
    l: &ck_fields::DebrV131Fields,
    r: &ck_fields::DebrV131Fields,
    lo: usize,
    ro: usize,
    budget: &mut ResultBudget,
) -> Result<Box<DebrVersionDiff>, Error> {
    budget.charge(size_of::<DebrVersionDiff>())?;
    let fields = DebrFieldDiffs {
        edid: if l.edid().raw_bytes() == r.edid().raw_bytes() {
            TypedFieldDifference::Same
        } else {
            TypedFieldDifference::DifferentValue
        },
        pairs: if l
            .pairs()
            .iter()
            .map(debr_pair_bytes)
            .eq(r.pairs().iter().map(debr_pair_bytes))
        {
            TypedFieldDifference::Same
        } else {
            TypedFieldDifference::DifferentValue
        },
    };
    Ok(Box::new(DebrVersionDiff {
        fields,
        any_known_field_different: fields.any_known_field_different(),
        left_opaque_fields: lo,
        right_opaque_fields: ro,
        opaque_fields_compared: false,
    }))
}

fn debr_pair_bytes(p: &ck_fields::DebrPair) -> (&[u8], &[u8]) {
    (p.data.raw_bytes(), p.modt.raw_bytes())
}
