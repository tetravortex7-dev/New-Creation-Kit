use std::cmp::Ordering;
use std::fmt;

use ck_format::{
    ByteSpan, FourCc, GroupHeader, GroupLabelKind, HedrFields, RecordHeader, SubrecordSizeKind,
    SubrecordView,
};
use ck_io::{SourceGeneration, SourceInstanceId};
use ck_keys::{RawFormId, RawResolution, SessionFormKey, SessionPluginSlot, StableFormKey};
use ck_masters::{PluginKey, SourceRevision};

use crate::schema::{LocalizedTableKind, SchemaCoverage};

pub const MAX_FIELD_PATH_DEPTH: usize = 4;
pub const DEFAULT_MAX_FIELDS_PER_RECORD: usize = 65_536;
pub const DEFAULT_MAX_FORM_REFS_PER_RECORD: usize = 262_144;
pub const DEFAULT_MAX_FORM_REFS_PER_ARRAY: usize = 262_144;
pub const DEFAULT_MAX_GROUP_DEPTH: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractLimits {
    pub max_fields_per_record: usize,
    pub max_form_refs_per_record: usize,
    pub max_form_refs_per_array: usize,
    pub max_group_depth: usize,
}

impl ExtractLimits {
    pub const fn default_limits() -> Self {
        Self {
            max_fields_per_record: DEFAULT_MAX_FIELDS_PER_RECORD,
            max_form_refs_per_record: DEFAULT_MAX_FORM_REFS_PER_RECORD,
            max_form_refs_per_array: DEFAULT_MAX_FORM_REFS_PER_ARRAY,
            max_group_depth: DEFAULT_MAX_GROUP_DEPTH,
        }
    }
}

impl Default for ExtractLimits {
    fn default() -> Self {
        Self::default_limits()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldPathSegment {
    pub tag: FourCc,
    pub occurrence: u32,
}

impl FieldPathSegment {
    pub const fn new(tag: FourCc, occurrence: u32) -> Self {
        Self { tag, occurrence }
    }
}

impl PartialOrd for FieldPathSegment {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FieldPathSegment {
    fn cmp(&self, other: &Self) -> Ordering {
        self.tag
            .0
            .cmp(&other.tag.0)
            .then_with(|| self.occurrence.cmp(&other.occurrence))
    }
}

impl fmt::Display for FieldPathSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}[{}]", self.tag, self.occurrence)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldPath {
    segments: [FieldPathSegment; MAX_FIELD_PATH_DEPTH],
    len: u8,
}

impl PartialOrd for FieldPath {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FieldPath {
    fn cmp(&self, other: &Self) -> Ordering {
        self.segments().cmp(other.segments())
    }
}

impl FieldPath {
    pub const fn root(tag: FourCc, occurrence: u32) -> Self {
        let placeholder = FieldPathSegment::new(FourCc([0; 4]), 0);
        Self {
            segments: [
                FieldPathSegment::new(tag, occurrence),
                placeholder,
                placeholder,
                placeholder,
            ],
            len: 1,
        }
    }

    pub const fn from_parent_and_leaf(parent: FieldPathSegment, leaf: FieldPathSegment) -> Self {
        let placeholder = FieldPathSegment::new(FourCc([0; 4]), 0);
        Self {
            segments: [parent, leaf, placeholder, placeholder],
            len: 2,
        }
    }

    pub fn push(&self, segment: FieldPathSegment) -> Option<Self> {
        let len = usize::from(self.len);
        if len >= MAX_FIELD_PATH_DEPTH {
            return None;
        }
        let mut next = *self;
        next.segments[len] = segment;
        next.len += 1;
        Some(next)
    }

    pub fn segments(&self) -> &[FieldPathSegment] {
        &self.segments[..usize::from(self.len)]
    }

    pub fn leaf(&self) -> FieldPathSegment {
        self.segments[usize::from(self.len) - 1]
    }

    pub const fn depth(&self) -> usize {
        self.len as usize
    }
}

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, seg) in self.segments().iter().enumerate() {
            if i > 0 {
                write!(f, "/")?;
            }
            write!(f, "{}", seg)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpanSpace {
    SourceFile {
        source_generation: SourceGeneration,
        source_instance: SourceInstanceId,
    },
    DecodedBody {
        source_generation: SourceGeneration,
        source_instance: SourceInstanceId,
        record_seq: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubrecordFraming {
    pub subrecord_index: usize,
    pub tag: FourCc,
    pub header_span: ByteSpan,
    pub data_span: ByteSpan,
    pub raw_short_len: u16,
    pub size_kind: SubrecordSizeKind,
    pub space: SpanSpace,
}

impl SubrecordFraming {
    pub const fn from_view(view: SubrecordView, space: SpanSpace) -> Self {
        Self {
            subrecord_index: view.index,
            tag: view.tag,
            header_span: view.header_span,
            data_span: view.data_span,
            raw_short_len: view.raw_short_len,
            size_kind: view.size_kind,
            space,
        }
    }

    pub fn total_span(&self) -> Option<ByteSpan> {
        let start = match self.size_kind {
            SubrecordSizeKind::Short(_) => self.header_span.offset,
            SubrecordSizeKind::Extended { marker_span, .. } => marker_span.offset,
        };
        let end = self.data_span.checked_end()?;
        let len = end.checked_sub(start)?;
        Some(ByteSpan::new(start, len))
    }

    pub const fn has_extended_size(&self) -> bool {
        matches!(self.size_kind, SubrecordSizeKind::Extended { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormIdFact {
    pub raw: RawFormId,
    pub source_slot: SessionPluginSlot,
    pub resolution: RawResolution,
    pub session_key: Option<SessionFormKey>,
}

impl FormIdFact {
    pub const fn raw_u32(&self) -> u32 {
        self.raw.raw()
    }

    pub fn stable_key(&self) -> Option<&StableFormKey> {
        self.resolution.stable_key()
    }

    pub const fn session_key(&self) -> Option<SessionFormKey> {
        self.session_key
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordFormIdFact {
    FileHeader { raw: u32 },
    Form(FormIdFact),
}

impl RecordFormIdFact {
    pub fn as_form(&self) -> Option<&FormIdFact> {
        match self {
            Self::FileHeader { .. } => None,
            Self::Form(fact) => Some(fact),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupFrame {
    pub group_id: u64,
    pub parent_group_id: Option<u64>,
    pub depth: u32,
    pub header_span: ByteSpan,
    pub total_span: ByteSpan,
    pub header: GroupHeader,
    pub label_kind: GroupLabelKind,
    pub parent_form_id: Option<FormIdFact>,
    pub source_generation: SourceGeneration,
    pub source_instance: SourceInstanceId,
    pub source_slot: SessionPluginSlot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpaqueBlockReason {
    OpaqueNonSubrecordBody,
    UnknownRecordType,
    UnknownRecordVersion { internal_version: u16 },
    OpaqueFieldPresent,
    PartialRecordSchema,
    UnresolvedFormIdPresent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemapSafety {
    SchemaCovered,
    OpaqueBlocked(OpaqueBlockReason),
}

impl RemapSafety {
    pub const fn allows_remap(self) -> bool {
        matches!(self, Self::SchemaCovered)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorIdView<'a> {
    pub raw_bytes: &'a [u8],
    pub text_bytes: &'a [u8],
    pub nul_terminated: bool,
    pub has_interior_nul: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorIdOwned {
    pub raw_bytes: Vec<u8>,
    pub text_len: usize,
    pub nul_terminated: bool,
    pub has_interior_nul: bool,
}

impl EditorIdOwned {
    pub fn text_bytes(&self) -> &[u8] {
        &self.raw_bytes[..self.text_len]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalizedStringView<'a> {
    Inline {
        raw_bytes: &'a [u8],
    },
    StringId {
        id: u32,
        table: LocalizedTableKind,
        source_plugin: PluginKey,
        source_revision: Option<SourceRevision>,
        raw_bytes: [u8; 4],
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalizedStringOwned {
    Inline {
        raw_bytes: Vec<u8>,
    },
    StringId {
        id: u32,
        table: LocalizedTableKind,
        source_plugin: PluginKey,
        source_revision: Option<SourceRevision>,
        raw_bytes: [u8; 4],
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValueView<'a> {
    Hedr(HedrFields),
    EditorId(EditorIdView<'a>),
    MasterName(&'a [u8]),
    U64(u64),
    U32(u32),
    FixedBytes(&'a [u8]),
    FormIdRef(FormIdFact),
    FormIdArray(Vec<FormIdFact>),
    LocalizedString(LocalizedStringView<'a>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValueOwned {
    Hedr(HedrFields),
    EditorId(EditorIdOwned),
    MasterName(Vec<u8>),
    U64(u64),
    U32(u32),
    FixedBytes(Vec<u8>),
    FormIdRef(FormIdFact),
    FormIdArray(Vec<FormIdFact>),
    LocalizedString(LocalizedStringOwned),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpaqueFieldView<'a> {
    pub path: FieldPath,
    pub framing: SubrecordFraming,
    pub raw_bytes: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpaqueFieldOwned {
    pub path: FieldPath,
    pub framing: SubrecordFraming,
    pub raw_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldEntryView<'a> {
    Known {
        path: FieldPath,
        framing: SubrecordFraming,
        value: FieldValueView<'a>,
    },
    Opaque(OpaqueFieldView<'a>),
}

impl<'a> FieldEntryView<'a> {
    pub const fn path(&self) -> FieldPath {
        match self {
            Self::Known { path, .. } => *path,
            Self::Opaque(opaque) => opaque.path,
        }
    }

    pub const fn framing(&self) -> SubrecordFraming {
        match self {
            Self::Known { framing, .. } => *framing,
            Self::Opaque(opaque) => opaque.framing,
        }
    }

    pub const fn is_opaque(&self) -> bool {
        matches!(self, Self::Opaque(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldEntryOwned {
    Known {
        path: FieldPath,
        framing: SubrecordFraming,
        value: FieldValueOwned,
    },
    Opaque(OpaqueFieldOwned),
}

impl FieldEntryOwned {
    pub const fn path(&self) -> FieldPath {
        match self {
            Self::Known { path, .. } => *path,
            Self::Opaque(opaque) => opaque.path,
        }
    }

    pub const fn framing(&self) -> SubrecordFraming {
        match self {
            Self::Known { framing, .. } => *framing,
            Self::Opaque(opaque) => opaque.framing,
        }
    }

    pub const fn is_opaque(&self) -> bool {
        matches!(self, Self::Opaque(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordBodyView<'a> {
    Parsed {
        schema_coverage: SchemaCoverage,
        entries: Vec<FieldEntryView<'a>>,
    },
    OpaqueRecord {
        reason: OpaqueBlockReason,
        raw_body: &'a [u8],
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordBodyOwned {
    Parsed {
        schema_coverage: SchemaCoverage,
        entries: Vec<FieldEntryOwned>,
    },
    OpaqueRecord {
        reason: OpaqueBlockReason,
        raw_body: Option<Vec<u8>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordFactsView<'a> {
    pub plugin_key: PluginKey,
    pub source_revision: Option<SourceRevision>,
    pub source_slot: SessionPluginSlot,
    pub file_localized: bool,
    pub record_seq: u64,
    pub header_span: ByteSpan,
    pub payload_span: ByteSpan,
    pub is_compressed: bool,
    pub span_space: SpanSpace,
    pub header: RecordHeader,
    pub form_id: RecordFormIdFact,
    pub group_path: &'a [GroupFrame],
    pub remap_safety: RemapSafety,
    pub body: RecordBodyView<'a>,
}

impl<'a> RecordFactsView<'a> {
    pub fn entries(&self) -> &[FieldEntryView<'a>] {
        match &self.body {
            RecordBodyView::Parsed { entries, .. } => entries,
            RecordBodyView::OpaqueRecord { .. } => &[],
        }
    }

    pub fn editor_id(&self) -> Option<EditorIdView<'a>> {
        self.entries().iter().find_map(|entry| match entry {
            FieldEntryView::Known {
                value: FieldValueView::EditorId(edid),
                ..
            } => Some(*edid),
            _ => None,
        })
    }

    pub fn hedr(&self) -> Option<HedrFields> {
        self.entries().iter().find_map(|entry| match entry {
            FieldEntryView::Known {
                value: FieldValueView::Hedr(hedr),
                ..
            } => Some(*hedr),
            _ => None,
        })
    }

    pub fn form_references(&self) -> impl Iterator<Item = (FieldPath, &FormIdFact)> {
        self.entries().iter().flat_map(|entry| {
            let (path, slice): (FieldPath, &[FormIdFact]) = match entry {
                FieldEntryView::Known {
                    path,
                    value: FieldValueView::FormIdRef(fact),
                    ..
                } => (*path, std::slice::from_ref(fact)),
                FieldEntryView::Known {
                    path,
                    value: FieldValueView::FormIdArray(facts),
                    ..
                } => (*path, facts.as_slice()),
                _ => (entry.path(), &[]),
            };
            slice.iter().map(move |fact| (path, fact))
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordFactsOwned {
    pub plugin_key: PluginKey,
    pub source_revision: Option<SourceRevision>,
    pub source_slot: SessionPluginSlot,
    pub file_localized: bool,
    pub record_seq: u64,
    pub header_span: ByteSpan,
    pub payload_span: ByteSpan,
    pub is_compressed: bool,
    pub span_space: SpanSpace,
    pub header: RecordHeader,
    pub form_id: RecordFormIdFact,
    pub group_path: Vec<GroupFrame>,
    pub remap_safety: RemapSafety,
    pub body: RecordBodyOwned,
}

impl RecordFactsOwned {
    pub fn entries(&self) -> &[FieldEntryOwned] {
        match &self.body {
            RecordBodyOwned::Parsed { entries, .. } => entries,
            RecordBodyOwned::OpaqueRecord { .. } => &[],
        }
    }

    pub fn editor_id(&self) -> Option<&EditorIdOwned> {
        self.entries().iter().find_map(|entry| match entry {
            FieldEntryOwned::Known {
                value: FieldValueOwned::EditorId(edid),
                ..
            } => Some(edid),
            _ => None,
        })
    }

    pub fn hedr(&self) -> Option<HedrFields> {
        self.entries().iter().find_map(|entry| match entry {
            FieldEntryOwned::Known {
                value: FieldValueOwned::Hedr(hedr),
                ..
            } => Some(*hedr),
            _ => None,
        })
    }

    pub fn form_references(&self) -> impl Iterator<Item = (FieldPath, &FormIdFact)> {
        self.entries().iter().flat_map(|entry| {
            let (path, slice): (FieldPath, &[FormIdFact]) = match entry {
                FieldEntryOwned::Known {
                    path,
                    value: FieldValueOwned::FormIdRef(fact),
                    ..
                } => (*path, std::slice::from_ref(fact)),
                FieldEntryOwned::Known {
                    path,
                    value: FieldValueOwned::FormIdArray(facts),
                    ..
                } => (*path, facts.as_slice()),
                _ => (entry.path(), &[]),
            };
            slice.iter().map(move |fact| (path, fact))
        })
    }
}
