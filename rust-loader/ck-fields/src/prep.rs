use ck_decode::DecodedRecordView;
use ck_format::{
    EndGroupEvent, GroupLabelKind, Tes4Header, WalkEvent, FILE_FLAG_LOCALIZED, FOURCC_GRUP,
    FOURCC_TES4,
};
use ck_keys::{KeySession, PluginKeyResolver, RawFormContext};
use ck_masters::{parse_master_key, MastNulPolicy, PluginKey, RawMasterName};
use ck_prep::{Config, Event, Failure, Position, Session as PrepSession, Source, Summary};

use crate::error::{FieldError, FieldErrorKind, PrepFieldsError};
use crate::extract::{extract_record_view, resolve_form_id_u32, RecordExtractContext};
use crate::schema::SchemaRegistry;
use crate::types::{GroupFrame, RecordBodyView, RecordFactsView};

pub struct PluginPrepBinding<'a> {
    pub plugin_key: PluginKey,
    pub source: Source<'a>,
}

impl<'a> PluginPrepBinding<'a> {
    pub const fn new(plugin_key: PluginKey, source: Source<'a>) -> Self {
        Self { plugin_key, source }
    }
}

pub enum FieldStreamEvent<'a> {
    BeginGroup {
        position: Position,
        plugin_key: &'a PluginKey,
        frame: &'a GroupFrame,
    },
    Record {
        position: Position,
        facts: RecordFactsView<'a>,
        decoded: DecodedRecordView<'a>,
    },
    EndGroup {
        position: Position,
        plugin_key: &'a PluginKey,
        event: EndGroupEvent,
    },
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PrepFieldsStats {
    pub files: usize,
    pub groups: u64,
    pub records: u64,
    pub parsed_records: u64,
    pub opaque_records: u64,
    pub known_fields: u64,
    pub opaque_fields: u64,
    pub form_references: u64,
}

#[derive(Debug)]
pub struct PrepFieldSummary {
    pub prep: Summary,
    pub stats: PrepFieldsStats,
}

struct FileState {
    file_index: usize,
    seen_tes4: bool,
    file_localized: bool,
    group_stack: Vec<GroupFrame>,
}

impl FileState {
    fn new(file_index: usize) -> Self {
        Self {
            file_index,
            seen_tes4: false,
            file_localized: false,
            group_stack: Vec::new(),
        }
    }
}

struct StreamProcessor<'a> {
    registry: &'a SchemaRegistry,
    key_session: &'a KeySession,
    resolvers: Vec<PluginKeyResolver<'a>>,
    active: Option<FileState>,
    stats: PrepFieldsStats,
}

impl<'a> StreamProcessor<'a> {
    fn new(
        registry: &'a SchemaRegistry,
        key_session: &'a KeySession,
        bindings: &[PluginPrepBinding<'_>],
    ) -> Result<Self, FieldError> {
        let mut resolvers = Vec::with_capacity(bindings.len());
        for binding in bindings {
            let resolver = key_session
                .plugin_resolver(&binding.plugin_key)
                .map_err(|err| FieldError::new(FieldErrorKind::Key(err)))?;
            resolvers.push(resolver);
        }
        Ok(Self {
            registry,
            key_session,
            resolvers,
            active: None,
            stats: PrepFieldsStats::default(),
        })
    }

    fn finish_active_file(&mut self) -> Result<(), FieldError> {
        if let Some(state) = self.active.take() {
            if !state.seen_tes4 {
                return Err(
                    FieldError::new(FieldErrorKind::MissingTes4Record).with_position(Position {
                        file: state.file_index,
                        event: 0,
                    }),
                );
            }
            if !state.group_stack.is_empty() {
                return Err(FieldError::new(FieldErrorKind::UnclosedGroupsAtFileEnd {
                    remaining: state.group_stack.len(),
                })
                .with_position(Position {
                    file: state.file_index,
                    event: 0,
                }));
            }
        }
        Ok(())
    }

    fn ensure_file_state(&mut self, file_index: usize) -> Result<&mut FileState, FieldError> {
        let switch = match &self.active {
            Some(state) => state.file_index != file_index,
            None => true,
        };
        if switch {
            self.finish_active_file()?;
            self.active = Some(FileState::new(file_index));
            self.stats.files += 1;
        }
        Ok(self.active.as_mut().expect("active file state"))
    }

    fn handle_event(
        &mut self,
        event: Event<'_>,
        consumer: &mut impl FnMut(FieldStreamEvent<'_>) -> Result<bool, FieldError>,
    ) -> Result<bool, FieldError> {
        let pos = event.position;
        if pos.file >= self.resolvers.len() {
            return Err(FieldError::new(FieldErrorKind::FileBindingCountMismatch {
                bindings: self.resolvers.len(),
                sources: pos.file + 1,
            })
            .with_position(pos));
        }

        let resolver = self.resolvers[pos.file];
        let key_session = self.key_session;
        let registry = self.registry;

        let _ = self.ensure_file_state(pos.file)?;
        let state = self.active.as_mut().expect("active file state");

        match event.framing {
            WalkEvent::BeginGroup(bg) => {
                if !state.seen_tes4 {
                    return Err(
                        FieldError::new(FieldErrorKind::MissingTes4Record).with_position(pos)
                    );
                }
                let expected_parent = state.group_stack.last().map(|g| g.group_id);
                let expected_depth = state.group_stack.len() as u32;
                if bg.parent_group_id != expected_parent || bg.depth != expected_depth {
                    return Err(FieldError::new(FieldErrorKind::GroupNestingMismatch {
                        expected_parent,
                        actual_parent: bg.parent_group_id,
                        expected_depth,
                        actual_depth: bg.depth,
                    })
                    .with_position(pos)
                    .with_offset(bg.header_span.offset));
                }

                let label_kind = bg.header.typed_label();
                let parent_form_id = match label_kind {
                    GroupLabelKind::ParentFormId(raw_parent) => {
                        let label_offset =
                            bg.header_span.offset.checked_add(8).ok_or_else(|| {
                                FieldError::new(FieldErrorKind::OffsetOverflow)
                                    .with_position(pos)
                                    .with_offset(bg.header_span.offset)
                            })?;
                        let ctx = RawFormContext::field_reference(
                            Some(FOURCC_GRUP),
                            None,
                            None,
                            Some(label_offset),
                        );
                        let fact = resolve_form_id_u32(
                            key_session,
                            resolver,
                            raw_parent,
                            ctx,
                            None,
                            FOURCC_GRUP,
                            None,
                            label_offset,
                        )
                        .map_err(|err| err.with_position(pos))?;
                        Some(fact)
                    }
                    _ => None,
                };

                state.group_stack.push(GroupFrame {
                    group_id: bg.group_id,
                    parent_group_id: bg.parent_group_id,
                    depth: bg.depth,
                    header_span: bg.header_span,
                    total_span: bg.total_span,
                    header: bg.header,
                    label_kind,
                    parent_form_id,
                });
                self.stats.groups += 1;

                let frame = state.group_stack.last().expect("pushed group frame");
                consumer(FieldStreamEvent::BeginGroup {
                    position: pos,
                    plugin_key: &resolver.plugin().key,
                    frame,
                })
            }
            WalkEvent::EndGroup(eg) => {
                let Some(popped) = state.group_stack.pop() else {
                    return Err(FieldError::new(FieldErrorKind::GroupCloseMismatch {
                        expected_group_id: None,
                        actual_group_id: eg.group_id,
                    })
                    .with_position(pos)
                    .with_offset(eg.total_span.offset));
                };
                if popped.group_id != eg.group_id {
                    return Err(FieldError::new(FieldErrorKind::GroupCloseMismatch {
                        expected_group_id: Some(popped.group_id),
                        actual_group_id: eg.group_id,
                    })
                    .with_position(pos)
                    .with_offset(eg.total_span.offset));
                }
                consumer(FieldStreamEvent::EndGroup {
                    position: pos,
                    plugin_key: &resolver.plugin().key,
                    event: *eg,
                })
            }
            WalkEvent::Record(rec) => {
                let decoded = event.record.ok_or_else(|| {
                    FieldError::new(FieldErrorKind::MissingDecodedRecordView)
                        .with_position(pos)
                        .with_record(rec.seq, rec.header.record_type)
                        .with_offset(rec.header_span.offset)
                })?;

                let expected_parent = state.group_stack.last().map(|g| g.group_id);
                let expected_depth = state.group_stack.len() as u32;
                if rec.parent_group_id != expected_parent || rec.depth != expected_depth {
                    return Err(FieldError::new(FieldErrorKind::GroupNestingMismatch {
                        expected_parent,
                        actual_parent: rec.parent_group_id,
                        expected_depth,
                        actual_depth: rec.depth,
                    })
                    .with_position(pos)
                    .with_record(rec.seq, rec.header.record_type)
                    .with_offset(rec.header_span.offset));
                }

                if rec.seq == 0 {
                    if rec.header.record_type != FOURCC_TES4 {
                        return Err(FieldError::new(FieldErrorKind::MissingTes4Record)
                            .with_position(pos)
                            .with_record(rec.seq, rec.header.record_type)
                            .with_offset(rec.header_span.offset));
                    }
                    let Some(tes4) = rec.tes4.as_deref() else {
                        return Err(FieldError::new(FieldErrorKind::MissingTes4Record)
                            .with_position(pos)
                            .with_record(rec.seq, rec.header.record_type)
                            .with_offset(rec.header_span.offset));
                    };
                    verify_tes4_against_plugin(key_session, resolver, tes4, &decoded, pos)?;
                    state.seen_tes4 = true;
                    state.file_localized = (rec.header.flags & FILE_FLAG_LOCALIZED) != 0;
                } else {
                    if !state.seen_tes4 {
                        return Err(FieldError::new(FieldErrorKind::MissingTes4Record)
                            .with_position(pos)
                            .with_record(rec.seq, rec.header.record_type)
                            .with_offset(rec.header_span.offset));
                    }
                    if rec.header.record_type == FOURCC_TES4 {
                        return Err(FieldError::new(FieldErrorKind::UnexpectedTes4Record {
                            record_seq: rec.seq,
                        })
                        .with_position(pos)
                        .with_record(rec.seq, rec.header.record_type)
                        .with_offset(rec.header_span.offset));
                    }
                }

                let mut extract_ctx =
                    RecordExtractContext::new(state.file_localized, &state.group_stack);
                if let Some(tes4) = rec.tes4.as_deref() {
                    extract_ctx = extract_ctx.with_tes4(tes4);
                }

                let facts =
                    extract_record_view(registry, key_session, resolver, &decoded, extract_ctx)
                        .map_err(|err| err.with_position(pos))?;

                self.stats.records += 1;
                match &facts.body {
                    RecordBodyView::Parsed { entries, .. } => {
                        self.stats.parsed_records += 1;
                        for entry in entries {
                            if entry.is_opaque() {
                                self.stats.opaque_fields += 1;
                            } else {
                                self.stats.known_fields += 1;
                            }
                        }
                        self.stats.form_references += facts.form_references().count() as u64;
                    }
                    RecordBodyView::OpaqueRecord { .. } => {
                        self.stats.opaque_records += 1;
                    }
                }

                consumer(FieldStreamEvent::Record {
                    position: pos,
                    facts,
                    decoded,
                })
            }
        }
    }
}

fn verify_tes4_against_plugin(
    key_session: &KeySession,
    resolver: PluginKeyResolver<'_>,
    tes4: &Tes4Header,
    decoded: &DecodedRecordView<'_>,
    pos: Position,
) -> Result<(), FieldError> {
    let plugin = resolver.plugin();
    if tes4.hedr != plugin.hedr {
        return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
            expected: plugin.key.clone(),
            reason: "TES4 HEDR fields do not match KeySession plugin namespace",
        })
        .with_position(pos)
        .with_record(0, FOURCC_TES4)
        .with_offset(tes4.hedr_span.offset));
    }

    let expected_masters = plugin.mast_version.masters();
    if tes4.masters.len() != expected_masters.len() {
        return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
            expected: plugin.key.clone(),
            reason: "TES4 MAST count does not match KeySession master table",
        })
        .with_position(pos)
        .with_record(0, FOURCC_TES4)
        .with_offset(decoded.binding().header_span.offset));
    }

    let base_offset = decoded.subrecord_base_offset();
    let body = decoded.body();
    for (idx, entry) in tes4.masters.iter().enumerate() {
        let raw_slice = entry.data_span.slice(base_offset, body).map_err(|err| {
            FieldError::new(FieldErrorKind::Format(err))
                .with_position(pos)
                .with_record(0, FOURCC_TES4)
                .with_offset(entry.data_span.offset)
        })?;
        let raw_name = RawMasterName::from_slice(raw_slice);
        let (parsed_key, _) = parse_master_key(
            &raw_name,
            key_session.name_policy(),
            MastNulPolicy::AllowOptionalTrailingNul,
        )
        .map_err(|_| {
            FieldError::new(FieldErrorKind::PluginBindingMismatch {
                expected: plugin.key.clone(),
                reason: "TES4 MAST name failed plugin key parsing",
            })
            .with_position(pos)
            .with_record(0, FOURCC_TES4)
            .with_offset(entry.data_span.offset)
        })?;
        if parsed_key != expected_masters[idx] {
            return Err(FieldError::new(FieldErrorKind::PluginBindingMismatch {
                expected: plugin.key.clone(),
                reason: "TES4 MAST entry does not match KeySession master table order",
            })
            .with_position(pos)
            .with_record(0, FOURCC_TES4)
            .with_offset(entry.data_span.offset));
        }
    }

    Ok(())
}

pub fn run_prep_fields(
    prep_config: Config,
    registry: &SchemaRegistry,
    key_session: &KeySession,
    bindings: &[PluginPrepBinding<'_>],
    consumer: impl FnMut(FieldStreamEvent<'_>) -> Result<bool, FieldError>,
) -> Result<PrepFieldSummary, PrepFieldsError> {
    let prep_session = PrepSession::new(prep_config);
    run_prep_fields_with_session(&prep_session, registry, key_session, bindings, consumer)
}

pub fn run_prep_fields_with_session(
    prep_session: &PrepSession,
    registry: &SchemaRegistry,
    key_session: &KeySession,
    bindings: &[PluginPrepBinding<'_>],
    mut consumer: impl FnMut(FieldStreamEvent<'_>) -> Result<bool, FieldError>,
) -> Result<PrepFieldSummary, PrepFieldsError> {
    let mut processor =
        StreamProcessor::new(registry, key_session, bindings).map_err(PrepFieldsError::Field)?;
    let sources: Vec<Source<'_>> = bindings.iter().map(|b| b.source).collect();
    let mut field_error: Option<FieldError> = None;

    let prep_result = prep_session.run(&sources, |event| {
        match processor.handle_event(event, &mut consumer) {
            Ok(keep_going) => keep_going,
            Err(err) => {
                field_error = Some(err);
                false
            }
        }
    });

    match prep_result {
        Ok(prep) => {
            processor
                .finish_active_file()
                .map_err(PrepFieldsError::Field)?;
            Ok(PrepFieldSummary {
                prep,
                stats: processor.stats,
            })
        }
        Err(prep_err) => {
            if let Some(err) = field_error {
                if matches!(prep_err.failure, Failure::ConsumerStopped) {
                    return Err(PrepFieldsError::Field(err));
                }
            }
            if matches!(prep_err.failure, Failure::ConsumerStopped) {
                return Err(PrepFieldsError::ConsumerStopped {
                    position: prep_err.position,
                });
            }
            Err(PrepFieldsError::Prep(prep_err))
        }
    }
}
