use ck_decode::DecodedRecordView;
use ck_format::{EndGroupEvent, GroupLabelKind, WalkEvent, FOURCC_GRUP, FOURCC_TES4};
use ck_keys::RawFormContext;
use ck_masters::PluginKey;
use ck_prep::{
    CancelObserver, Config, Event, Failure, Position, Session as PrepSession, Source, Summary,
};

use crate::binding::{BoundPluginContext, PluginPrepBinding};
use crate::decode_field::{resolve_form_id_u32, CancelProbe};
use crate::error::{FieldError, FieldErrorKind, PrepFieldsError};
use crate::extract::{extract_record_view_inner, GroupPath};
use crate::groups::verify_group_bounds;
use crate::schema::SchemaRegistry;
use crate::types::{ExtractLimits, GroupFrame, RecordBodyView, RecordFactsView, SpanSpace};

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

pub(crate) struct VerifiedGroupPath<'a>(&'a [GroupFrame]);

impl<'a> VerifiedGroupPath<'a> {
    pub(crate) fn as_slice(&self) -> &'a [GroupFrame] {
        self.0
    }
}

struct FileState {
    file_index: usize,
    seen_tes4: bool,
    next_record_seq: u64,
    group_stack: Vec<GroupFrame>,
}

impl FileState {
    fn new(file_index: usize) -> Self {
        Self {
            file_index,
            seen_tes4: false,
            next_record_seq: 0,
            group_stack: Vec::new(),
        }
    }
}

struct StreamProcessor<'a> {
    registry: &'a SchemaRegistry,
    contexts: Vec<BoundPluginContext<'a>>,
    limits: ExtractLimits,
    cancel: CancelObserver,
    active: Option<FileState>,
    stats: PrepFieldsStats,
}

impl<'a> StreamProcessor<'a> {
    fn new(
        registry: &'a SchemaRegistry,
        bindings: &[PluginPrepBinding<'a>],
        limits: ExtractLimits,
        cancel: CancelObserver,
    ) -> Result<Self, FieldError> {
        if let Some(first) = bindings.first() {
            let expected_plan = first.context().plan_snapshot_id();
            let expected_session = first.context().session_instance_id();
            for (idx, binding) in bindings.iter().enumerate().skip(1) {
                let ctx = binding.context();
                if ctx.plan_snapshot_id() != expected_plan
                    || ctx.session_instance_id() != expected_session
                {
                    return Err(FieldError::new(FieldErrorKind::MixedSessionOrPlanBindings)
                        .with_position(Position {
                            file: idx,
                            event: 0,
                        }));
                }
            }
        }
        let contexts = bindings.iter().map(|b| b.context()).collect();
        Ok(Self {
            registry,
            contexts,
            limits,
            cancel,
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
        if pos.file >= self.contexts.len() {
            return Err(FieldError::new(FieldErrorKind::FileBindingCountMismatch {
                bindings: self.contexts.len(),
                sources: pos.file + 1,
            })
            .with_position(pos));
        }

        let ctx = self.contexts[pos.file];
        let resolver = ctx.resolver();
        let registry = self.registry;
        let limits = self.limits;
        let source_identity = ctx.source_identity();
        let source_space = SpanSpace::SourceFile {
            source_generation: source_identity.generation(),
            source_instance: source_identity.instance_id(),
        };

        let _ = self.ensure_file_state(pos.file)?;
        let state = self.active.as_mut().expect("active file state");

        let attach_callback_pos = |err: FieldError| {
            if err.position.is_none() {
                err.with_position(pos)
            } else {
                err
            }
        };

        match event.framing {
            WalkEvent::BeginGroup(bg) => {
                if !state.seen_tes4 {
                    return Err(FieldError::new(FieldErrorKind::MissingTes4Record)
                        .with_position(pos)
                        .with_span_space(source_space));
                }
                if state.group_stack.len() >= limits.max_group_depth {
                    return Err(FieldError::new(FieldErrorKind::GroupDepthLimitExceeded {
                        depth: state.group_stack.len().saturating_add(1),
                        limit: limits.max_group_depth,
                    })
                    .with_position(pos)
                    .with_offset(bg.header_span.offset)
                    .with_span_space(source_space));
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
                    .with_offset(bg.header_span.offset)
                    .with_span_space(source_space));
                }

                let label_kind = bg.header.typed_label();
                let parent_form_id = match label_kind {
                    GroupLabelKind::ParentFormId(raw_parent) => {
                        let label_offset =
                            bg.header_span.offset.checked_add(8).ok_or_else(|| {
                                FieldError::new(FieldErrorKind::OffsetOverflow)
                                    .with_position(pos)
                                    .with_offset(bg.header_span.offset)
                                    .with_span_space(source_space)
                            })?;
                        let raw_ctx = RawFormContext::field_reference(
                            Some(FOURCC_GRUP),
                            None,
                            None,
                            Some(label_offset),
                        );
                        let fact = resolve_form_id_u32(
                            resolver,
                            raw_parent,
                            raw_ctx,
                            None,
                            FOURCC_GRUP,
                            None,
                            label_offset,
                            source_space,
                        )
                        .map_err(|err| err.with_position(pos))?;
                        Some(fact)
                    }
                    _ => None,
                };

                let frame = GroupFrame {
                    group_id: bg.group_id,
                    parent_group_id: bg.parent_group_id,
                    depth: bg.depth,
                    header_span: bg.header_span,
                    total_span: bg.total_span,
                    header: bg.header,
                    label_kind,
                    parent_form_id,
                    source_generation: source_identity.generation(),
                    source_instance: source_identity.instance_id(),
                    source_slot: resolver.plugin().slot,
                };
                verify_group_bounds(&frame, state.group_stack.last(), source_identity.byte_len())
                    .map_err(|err| {
                    err.with_position(pos)
                        .with_offset(bg.header_span.offset)
                        .with_span_space(source_space)
                })?;
                state.group_stack.push(frame);
                self.stats.groups += 1;

                let frame = state.group_stack.last().expect("pushed group frame");
                consumer(FieldStreamEvent::BeginGroup {
                    position: pos,
                    plugin_key: &resolver.plugin().key,
                    frame,
                })
                .map_err(attach_callback_pos)
            }
            WalkEvent::EndGroup(eg) => {
                let Some(popped) = state.group_stack.pop() else {
                    return Err(FieldError::new(FieldErrorKind::GroupCloseMismatch {
                        expected_group_id: None,
                        actual_group_id: eg.group_id,
                    })
                    .with_position(pos)
                    .with_offset(eg.total_span.offset)
                    .with_span_space(source_space));
                };
                if popped.group_id != eg.group_id {
                    return Err(FieldError::new(FieldErrorKind::GroupCloseMismatch {
                        expected_group_id: Some(popped.group_id),
                        actual_group_id: eg.group_id,
                    })
                    .with_position(pos)
                    .with_offset(eg.total_span.offset)
                    .with_span_space(source_space));
                }
                if popped.parent_group_id != eg.parent_group_id
                    || popped.depth != eg.depth
                    || popped.total_span != eg.total_span
                    || popped.header != eg.header
                {
                    return Err(FieldError::new(FieldErrorKind::GroupContextMismatch {
                        reason: "closing group does not match opening frame",
                    })
                    .with_position(pos)
                    .with_offset(eg.total_span.offset)
                    .with_span_space(source_space));
                }
                consumer(FieldStreamEvent::EndGroup {
                    position: pos,
                    plugin_key: &resolver.plugin().key,
                    event: *eg,
                })
                .map_err(attach_callback_pos)
            }
            WalkEvent::Record(rec) => {
                let decoded = event.record.ok_or_else(|| {
                    FieldError::new(FieldErrorKind::MissingDecodedRecordView)
                        .with_position(pos)
                        .with_record(rec.seq, rec.header.record_type)
                        .with_offset(rec.header_span.offset)
                        .with_span_space(source_space)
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
                    .with_offset(rec.header_span.offset)
                    .with_span_space(source_space));
                }

                if rec.seq != state.next_record_seq || decoded.binding().record_seq != rec.seq {
                    return Err(FieldError::new(FieldErrorKind::GroupContextMismatch {
                        reason: "record sequence contradicts ordered stream",
                    })
                    .with_position(pos)
                    .with_record(rec.seq, rec.header.record_type)
                    .with_offset(rec.header_span.offset)
                    .with_span_space(source_space));
                }

                if rec.seq == 0 {
                    if rec.header.record_type != FOURCC_TES4 || rec.tes4.is_none() {
                        return Err(FieldError::new(FieldErrorKind::MissingTes4Record)
                            .with_position(pos)
                            .with_record(rec.seq, rec.header.record_type)
                            .with_offset(rec.header_span.offset)
                            .with_span_space(source_space));
                    }
                    state.seen_tes4 = true;
                } else {
                    if !state.seen_tes4 {
                        return Err(FieldError::new(FieldErrorKind::MissingTes4Record)
                            .with_position(pos)
                            .with_record(rec.seq, rec.header.record_type)
                            .with_offset(rec.header_span.offset)
                            .with_span_space(source_space));
                    }
                    if rec.header.record_type == FOURCC_TES4 {
                        return Err(FieldError::new(FieldErrorKind::UnexpectedTes4Record {
                            record_seq: rec.seq,
                        })
                        .with_position(pos)
                        .with_record(rec.seq, rec.header.record_type)
                        .with_offset(rec.header_span.offset)
                        .with_span_space(source_space));
                    }
                }

                let facts = extract_record_view_inner(
                    registry,
                    ctx,
                    &decoded,
                    GroupPath::Verified(VerifiedGroupPath(&state.group_stack)),
                    rec.tes4.as_deref(),
                    Some(pos),
                    limits,
                    CancelProbe::Prep(&self.cancel),
                )?;

                state.next_record_seq += 1;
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
                .map_err(attach_callback_pos)
            }
        }
    }
}

pub fn run_prep_fields<'a>(
    prep_config: Config,
    registry: &SchemaRegistry,
    bindings: &[PluginPrepBinding<'a>],
    consumer: impl FnMut(FieldStreamEvent<'_>) -> Result<bool, FieldError>,
) -> Result<PrepFieldSummary, PrepFieldsError> {
    let prep_session = PrepSession::new(prep_config);
    run_prep_fields_with_session(
        &prep_session,
        registry,
        bindings,
        ExtractLimits::default(),
        consumer,
    )
}

pub fn run_prep_fields_with_session<'a>(
    prep_session: &PrepSession,
    registry: &SchemaRegistry,
    bindings: &[PluginPrepBinding<'a>],
    limits: ExtractLimits,
    mut consumer: impl FnMut(FieldStreamEvent<'_>) -> Result<bool, FieldError>,
) -> Result<PrepFieldSummary, PrepFieldsError> {
    let mut processor =
        StreamProcessor::new(registry, bindings, limits, prep_session.cancel_observer())
            .map_err(PrepFieldsError::Field)?;
    let sources: Vec<Source<'a>> = bindings.iter().map(|b| b.source()).collect();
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
                    if matches!(err.kind, FieldErrorKind::Cancelled) {
                        return Err(PrepFieldsError::Prep(ck_prep::Error {
                            position: err.position.unwrap_or(prep_err.position),
                            failure: Failure::Cancelled,
                        }));
                    }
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
