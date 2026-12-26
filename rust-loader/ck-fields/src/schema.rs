use std::collections::HashMap;

use ck_format::{FourCc, FOURCC_DATA, FOURCC_HEDR, FOURCC_MAST, FOURCC_TES4};

use crate::error::{FieldError, FieldErrorKind};
use crate::{FALLOUT4_INTERNAL_VERSION, FOURCC_EDID, FOURCC_LCTN};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VersionSpec {
    Exact(u16),
    Range { min: u16, max: u16 },
    Any,
}

impl VersionSpec {
    pub const fn matches(self, internal_version: u16) -> bool {
        match self {
            Self::Exact(v) => internal_version == v,
            Self::Range { min, max } => internal_version >= min && internal_version <= max,
            Self::Any => true,
        }
    }

    pub const fn overlaps(self, other: Self) -> bool {
        match (self, other) {
            (Self::Any, _) | (_, Self::Any) => true,
            (Self::Exact(a), Self::Exact(b)) => a == b,
            (Self::Exact(v), Self::Range { min, max })
            | (Self::Range { min, max }, Self::Exact(v)) => v >= min && v <= max,
            (
                Self::Range {
                    min: a_min,
                    max: a_max,
                },
                Self::Range {
                    min: b_min,
                    max: b_max,
                },
            ) => a_min <= b_max && b_min <= a_max,
        }
    }

    pub fn validate(self) -> Result<(), FieldError> {
        if let Self::Range { min, max } = self {
            if min > max {
                return Err(FieldError::new(FieldErrorKind::InvalidSchema {
                    reason: "version range min exceeds max",
                }));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SchemaCoverage {
    Partial,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cardinality {
    ZeroOrOne,
    ExactlyOne,
    ZeroOrMore,
    OneOrMore,
}

impl Cardinality {
    pub const fn is_required(self) -> bool {
        matches!(self, Self::ExactlyOne | Self::OneOrMore)
    }

    pub const fn max_occurrences(self) -> Option<u32> {
        match self {
            Self::ZeroOrOne | Self::ExactlyOne => Some(1),
            Self::ZeroOrMore | Self::OneOrMore => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrderConstraint {
    Any,
    MustBeFirst,
    ImmediatelyAfter(FourCc),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LocalizedTableKind {
    Strings,
    DlStrings,
    IlStrings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldKind {
    Hedr,
    EditorId,
    MasterName,
    MasterDataU64,
    U32,
    FixedBytes { exact_len: u64 },
    FormIdRef,
    FormIdArray,
    LocalizedString { table: LocalizedTableKind },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldRule {
    pub parent_tag: Option<FourCc>,
    pub tag: FourCc,
    pub kind: FieldKind,
    pub cardinality: Cardinality,
    pub order: OrderConstraint,
}

impl FieldRule {
    pub const fn root(
        tag: FourCc,
        kind: FieldKind,
        cardinality: Cardinality,
        order: OrderConstraint,
    ) -> Self {
        Self {
            parent_tag: None,
            tag,
            kind,
            cardinality,
            order,
        }
    }

    pub const fn child(
        parent_tag: FourCc,
        tag: FourCc,
        kind: FieldKind,
        cardinality: Cardinality,
        order: OrderConstraint,
    ) -> Self {
        Self {
            parent_tag: Some(parent_tag),
            tag,
            kind,
            cardinality,
            order,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSchema {
    pub record_type: FourCc,
    pub version: VersionSpec,
    pub coverage: SchemaCoverage,
    pub rules: Vec<FieldRule>,
}

impl RecordSchema {
    pub fn new(
        record_type: FourCc,
        version: VersionSpec,
        coverage: SchemaCoverage,
        rules: Vec<FieldRule>,
    ) -> Self {
        Self {
            record_type,
            version,
            coverage,
            rules,
        }
    }

    pub fn validate(&self) -> Result<(), FieldError> {
        self.version.validate()?;
        for (i, rule) in self.rules.iter().enumerate() {
            for other in &self.rules[..i] {
                if other.parent_tag == rule.parent_tag && other.tag == rule.tag {
                    return Err(FieldError::new(FieldErrorKind::InvalidSchema {
                        reason: "duplicate (parent_tag, tag) rule in record schema",
                    }));
                }
            }
            if let Some(parent) = rule.parent_tag {
                let has_parent = self
                    .rules
                    .iter()
                    .any(|r| r.parent_tag.is_none() && r.tag == parent);
                if !has_parent {
                    return Err(FieldError::new(FieldErrorKind::InvalidSchema {
                        reason: "child field rule references missing root parent_tag",
                    }));
                }
                if rule.order == OrderConstraint::MustBeFirst {
                    return Err(FieldError::new(FieldErrorKind::InvalidSchema {
                        reason: "child field rule cannot require MustBeFirst",
                    }));
                }
            }
            if let OrderConstraint::ImmediatelyAfter(prev) = rule.order {
                let has_prev = self.rules.iter().any(|r| r.tag == prev);
                if !has_prev {
                    return Err(FieldError::new(FieldErrorKind::InvalidSchema {
                        reason: "ImmediatelyAfter references unknown tag in record schema",
                    }));
                }
            }
        }
        Ok(())
    }

    pub fn has_children(&self, parent_tag: FourCc) -> bool {
        self.rules
            .iter()
            .any(|rule| rule.parent_tag == Some(parent_tag))
    }

    pub fn find_root_rule(&self, tag: FourCc) -> Option<(usize, &FieldRule)> {
        self.rules
            .iter()
            .enumerate()
            .find(|(_, rule)| rule.parent_tag.is_none() && rule.tag == tag)
    }

    pub fn find_child_rule(&self, parent_tag: FourCc, tag: FourCc) -> Option<(usize, &FieldRule)> {
        self.rules
            .iter()
            .enumerate()
            .find(|(_, rule)| rule.parent_tag == Some(parent_tag) && rule.tag == tag)
    }

    pub fn is_child_only_tag(&self, tag: FourCc) -> bool {
        let any_child = self
            .rules
            .iter()
            .any(|rule| rule.parent_tag.is_some() && rule.tag == tag);
        let any_root = self
            .rules
            .iter()
            .any(|rule| rule.parent_tag.is_none() && rule.tag == tag);
        any_child && !any_root
    }

    pub fn child_rules(&self, parent_tag: FourCc) -> impl Iterator<Item = (usize, &FieldRule)> {
        self.rules
            .iter()
            .enumerate()
            .filter(move |(_, rule)| rule.parent_tag == Some(parent_tag))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaMatch<'a> {
    Known(&'a RecordSchema),
    UnknownRecordType,
    UnknownRecordVersion { internal_version: u16 },
}

#[derive(Debug, Clone, Default)]
pub struct SchemaRegistry {
    by_type: HashMap<FourCc, Vec<RecordSchema>>,
}

impl SchemaRegistry {
    pub fn builder() -> SchemaRegistryBuilder {
        SchemaRegistryBuilder::default()
    }

    pub fn fallout4_proven() -> Self {
        SchemaRegistryBuilder::from_fallout4_proven().build()
    }

    pub fn fallout4_proven_with_experimental_lctn() -> Self {
        SchemaRegistryBuilder::from_fallout4_proven()
            .with_schema(Self::experimental_lctn_v131_edid_schema())
            .expect("experimental LCTN v131 schema must be valid")
            .build()
    }

    pub fn tes4_physical_schema() -> RecordSchema {
        RecordSchema::new(
            FOURCC_TES4,
            VersionSpec::Any,
            SchemaCoverage::Partial,
            vec![
                FieldRule::root(
                    FOURCC_HEDR,
                    FieldKind::Hedr,
                    Cardinality::ExactlyOne,
                    OrderConstraint::MustBeFirst,
                ),
                FieldRule::root(
                    FOURCC_MAST,
                    FieldKind::MasterName,
                    Cardinality::ZeroOrMore,
                    OrderConstraint::Any,
                ),
                FieldRule::child(
                    FOURCC_MAST,
                    FOURCC_DATA,
                    FieldKind::MasterDataU64,
                    Cardinality::ZeroOrOne,
                    OrderConstraint::ImmediatelyAfter(FOURCC_MAST),
                ),
            ],
        )
    }

    pub fn experimental_lctn_v131_edid_schema() -> RecordSchema {
        RecordSchema::new(
            FOURCC_LCTN,
            VersionSpec::Exact(FALLOUT4_INTERNAL_VERSION),
            SchemaCoverage::Partial,
            vec![FieldRule::root(
                FOURCC_EDID,
                FieldKind::EditorId,
                Cardinality::ZeroOrOne,
                OrderConstraint::Any,
            )],
        )
    }

    pub fn lookup(&self, record_type: FourCc, internal_version: u16) -> SchemaMatch<'_> {
        let Some(entries) = self.by_type.get(&record_type) else {
            return SchemaMatch::UnknownRecordType;
        };
        for schema in entries {
            if schema.version.matches(internal_version) {
                return SchemaMatch::Known(schema);
            }
        }
        SchemaMatch::UnknownRecordVersion { internal_version }
    }

    pub fn schema_count(&self) -> usize {
        self.by_type.values().map(Vec::len).sum()
    }
}

#[derive(Debug, Clone, Default)]
pub struct SchemaRegistryBuilder {
    by_type: HashMap<FourCc, Vec<RecordSchema>>,
}

impl SchemaRegistryBuilder {
    pub fn from_fallout4_proven() -> Self {
        Self::default()
            .with_schema(SchemaRegistry::tes4_physical_schema())
            .expect("proven TES4 schema must be valid")
    }

    pub fn with_fallout4_proven(self) -> Result<Self, FieldError> {
        self.with_schema(SchemaRegistry::tes4_physical_schema())
    }

    pub fn with_schema(mut self, schema: RecordSchema) -> Result<Self, FieldError> {
        schema.validate()?;
        let entry = self.by_type.entry(schema.record_type).or_default();
        for existing in entry.iter() {
            if existing.version.overlaps(schema.version) {
                return Err(FieldError::new(FieldErrorKind::InvalidSchema {
                    reason: "overlapping version specifications for record type",
                }));
            }
        }
        entry.push(schema);
        Ok(self)
    }

    pub fn build(self) -> SchemaRegistry {
        SchemaRegistry {
            by_type: self.by_type,
        }
    }
}
