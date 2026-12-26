use crate::error::{ErrorKind, FormatError, GroupContext, Limits, NeedMoreBytes, SubrecordPolicy};
use crate::header::{parse_raw_header, parse_tes4_header, read_u32_le};
use crate::subrecords::validate_subrecords;
use crate::types::{
    BeginGroupEvent, ByteSpan, CompressedEnvelope, EndGroupEvent, GroupHeader, RawHeader24,
    RecordEvent, RecordPayload, RecordSemantics, StepOutcome, UncompressedLayout, WalkEvent,
    WalkSummary,
};
use crate::{
    FOURCC_GRUP, FOURCC_TES4, GROUP_HEADER_SIZE, RECORD_HEADER_SIZE, TES4_MIN_PAYLOAD_SIZE,
};

#[derive(Debug, Clone, Copy)]
struct ActiveGroup {
    group_id: u64,
    parent_group_id: Option<u64>,
    depth: u32,
    header_offset: u64,
    end_offset: u64,
    header: GroupHeader,
}

impl ActiveGroup {
    const fn context(&self) -> GroupContext {
        GroupContext {
            group_id: self.group_id,
            depth: self.depth,
            header_offset: self.header_offset,
            end_offset: self.end_offset,
            group_type: self.header.group_type_raw,
            label: self.header.label,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PluginParser {
    total_len: u64,
    limits: Limits,
    policy: SubrecordPolicy,
    offset: u64,
    seen_tes4: bool,
    next_record_seq: u64,
    next_group_id: u64,
    group_count: u64,
    compressed_record_count: u64,
    total_compressed_stream_bytes: u64,
    total_declared_decoded_bytes: u64,
    max_group_depth_seen: u32,
    unknown_group_type_count: u64,
    opaque_record_count: u64,
    group_stack: Vec<ActiveGroup>,
    pending_header: Option<RawHeader24>,
}

impl PluginParser {
    pub fn new(total_len: u64, limits: Limits, policy: SubrecordPolicy) -> Self {
        Self {
            total_len,
            limits,
            policy,
            offset: 0,
            seen_tes4: false,
            next_record_seq: 0,
            next_group_id: 0,
            group_count: 0,
            compressed_record_count: 0,
            total_compressed_stream_bytes: 0,
            total_declared_decoded_bytes: 0,
            max_group_depth_seen: 0,
            unknown_group_type_count: 0,
            opaque_record_count: 0,
            group_stack: Vec::new(),
            pending_header: None,
        }
    }

    pub const fn offset(&self) -> u64 {
        self.offset
    }

    pub const fn total_len(&self) -> u64 {
        self.total_len
    }

    pub const fn record_count(&self) -> u64 {
        self.next_record_seq
    }

    pub const fn group_count(&self) -> u64 {
        self.group_count
    }

    pub const fn compressed_record_count(&self) -> u64 {
        self.compressed_record_count
    }

    pub const fn total_compressed_stream_bytes(&self) -> u64 {
        self.total_compressed_stream_bytes
    }

    pub const fn total_declared_decoded_bytes(&self) -> u64 {
        self.total_declared_decoded_bytes
    }

    pub const fn max_group_depth_seen(&self) -> u32 {
        self.max_group_depth_seen
    }

    pub const fn unknown_group_type_count(&self) -> u64 {
        self.unknown_group_type_count
    }

    pub const fn opaque_record_count(&self) -> u64 {
        self.opaque_record_count
    }

    fn current_group_context(&self) -> Option<GroupContext> {
        self.group_stack.last().map(ActiveGroup::context)
    }

    fn current_parent_group_id(&self) -> Option<u64> {
        self.group_stack.last().map(|g| g.group_id)
    }

    fn current_depth(&self) -> u32 {
        self.group_stack.len() as u32
    }

    fn container_end(&self) -> u64 {
        self.group_stack
            .last()
            .map(|g| g.end_offset)
            .unwrap_or(self.total_len)
    }

    fn window_slice<'a>(
        window_start: u64,
        window: &'a [u8],
        req_offset: u64,
        req_len: u64,
    ) -> Result<Result<&'a [u8], NeedMoreBytes>, FormatError> {
        if req_len == 0 {
            return Ok(Ok(&[]));
        }
        let window_end = window_start
            .checked_add(window.len() as u64)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, window_start))?;
        let req_end = req_offset
            .checked_add(req_len)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, req_offset))?;

        if req_offset < window_start || req_offset > window_end {
            return Ok(Err(NeedMoreBytes {
                offset: req_offset,
                min_bytes: req_len,
                available: 0,
            }));
        }

        let avail = window_end - req_offset;
        if req_end > window_end {
            return Ok(Err(NeedMoreBytes {
                offset: req_offset,
                min_bytes: req_len,
                available: avail,
            }));
        }

        let rel_start = usize::try_from(req_offset - window_start)
            .map_err(|_| FormatError::malformed(ErrorKind::IndexOutOfRange, req_offset))?;
        let len_usize = usize::try_from(req_len)
            .map_err(|_| FormatError::malformed(ErrorKind::IndexOutOfRange, req_offset))?;
        let rel_end = rel_start
            .checked_add(len_usize)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, req_offset))?;
        let slice = window
            .get(rel_start..rel_end)
            .ok_or_else(|| FormatError::malformed(ErrorKind::IndexOutOfRange, req_offset))?;
        Ok(Ok(slice))
    }

    pub fn next_step(
        &mut self,
        window_start: u64,
        window: &[u8],
    ) -> Result<StepOutcome, FormatError> {
        if self.pending_header.is_none() {
            if let Some(top) = self.group_stack.last() {
                if top.end_offset == self.offset {
                    let closed = self.group_stack.pop().unwrap();
                    let len = closed.end_offset - closed.header_offset;
                    return Ok(StepOutcome::Event(WalkEvent::EndGroup(EndGroupEvent {
                        group_id: closed.group_id,
                        parent_group_id: closed.parent_group_id,
                        depth: closed.depth,
                        total_span: ByteSpan::new(closed.header_offset, len),
                        header: closed.header,
                    })));
                }
            }

            if self.offset == self.total_len {
                if !self.seen_tes4 {
                    return Err(FormatError::malformed(ErrorKind::TruncatedHeader, 0)
                        .with_counts(RECORD_HEADER_SIZE, 0));
                }
                if let Some(top) = self.group_stack.last() {
                    return Err(
                        FormatError::malformed(ErrorKind::UnclosedGroup, self.offset)
                            .with_group(Some(top.context()))
                            .with_counts(top.end_offset, self.offset),
                    );
                }
                return Ok(StepOutcome::Finished);
            }
        }

        let container_end = self.container_end();
        let group_ctx = self.current_group_context();

        let raw = match self.pending_header {
            Some(cached) => cached,
            None => {
                let remaining_in_container =
                    container_end.checked_sub(self.offset).ok_or_else(|| {
                        FormatError::malformed(ErrorKind::OffsetOverflow, self.offset)
                            .with_group(group_ctx)
                    })?;

                if remaining_in_container < RECORD_HEADER_SIZE {
                    return Err(
                        FormatError::malformed(ErrorKind::TruncatedHeader, self.offset)
                            .with_group(group_ctx)
                            .with_counts(RECORD_HEADER_SIZE, remaining_in_container),
                    );
                }

                let hdr_bytes = match Self::window_slice(
                    window_start,
                    window,
                    self.offset,
                    RECORD_HEADER_SIZE,
                )? {
                    Ok(s) => s,
                    Err(need) => return Ok(StepOutcome::NeedMoreBytes(need)),
                };

                let parsed = parse_raw_header(hdr_bytes, self.offset)
                    .map_err(|e| e.with_group(group_ctx))?;
                self.pending_header = Some(parsed);
                parsed
            }
        };

        let outcome = if !self.seen_tes4 {
            self.step_tes4(raw.as_record_header(), window_start, window, container_end)
        } else if raw.tag == FOURCC_TES4 {
            Err(
                FormatError::malformed(ErrorKind::DuplicateTes4Header, self.offset)
                    .with_group(group_ctx),
            )
        } else if raw.tag == FOURCC_GRUP {
            self.step_group(raw.as_group_header(), container_end, group_ctx)
        } else {
            self.step_record(
                raw.as_record_header(),
                window_start,
                window,
                container_end,
                group_ctx,
            )
        };

        match &outcome {
            Ok(StepOutcome::NeedMoreBytes(_)) => {}
            _ => {
                self.pending_header = None;
            }
        }

        outcome
    }

    fn step_tes4(
        &mut self,
        header: crate::types::RecordHeader,
        window_start: u64,
        window: &[u8],
        container_end: u64,
    ) -> Result<StepOutcome, FormatError> {
        let rec_off = self.offset;
        if header.record_type != FOURCC_TES4 {
            return Err(FormatError::malformed(
                ErrorKind::InvalidTes4Header,
                rec_off,
            ));
        }
        if header.is_compressed() {
            return Err(
                FormatError::malformed(ErrorKind::CompressedTes4Header, rec_off)
                    .with_record_seq(Some(0)),
            );
        }
        if header.data_size < TES4_MIN_PAYLOAD_SIZE {
            return Err(
                FormatError::malformed(ErrorKind::InvalidHedrSubrecord, rec_off)
                    .with_record_seq(Some(0))
                    .with_counts(TES4_MIN_PAYLOAD_SIZE as u64, header.data_size as u64),
            );
        }

        let payload_offset = rec_off
            .checked_add(RECORD_HEADER_SIZE)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, rec_off))?;
        let payload_len = header.data_size as u64;
        let record_end = payload_offset
            .checked_add(payload_len)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, rec_off))?;

        if record_end > container_end {
            return Err(FormatError::malformed(ErrorKind::TruncatedPayload, rec_off)
                .with_record_seq(Some(0))
                .with_counts(payload_len, container_end.saturating_sub(payload_offset)));
        }

        if self.next_record_seq >= self.limits.max_total_records {
            return Err(FormatError::limit(ErrorKind::RecordCountExceeded, rec_off)
                .with_record_seq(Some(0))
                .with_counts(self.limits.max_total_records, self.next_record_seq + 1));
        }
        if payload_len > self.limits.max_single_record_bytes {
            return Err(FormatError::limit(ErrorKind::OversizedRecord, rec_off)
                .with_record_seq(Some(0))
                .with_counts(self.limits.max_single_record_bytes, payload_len));
        }
        if payload_len
            > self
                .limits
                .max_total_decoded_bytes
                .saturating_sub(self.total_declared_decoded_bytes)
        {
            return Err(
                FormatError::limit(ErrorKind::TotalDecodedBytesExceeded, rec_off)
                    .with_record_seq(Some(0))
                    .with_counts(
                        self.limits.max_total_decoded_bytes,
                        self.total_declared_decoded_bytes
                            .saturating_add(payload_len),
                    ),
            );
        }

        let payload_bytes =
            match Self::window_slice(window_start, window, payload_offset, payload_len)? {
                Ok(s) => s,
                Err(need) => return Ok(StepOutcome::NeedMoreBytes(need)),
            };

        let tes4 = parse_tes4_header(header, payload_bytes, rec_off)?;
        let sub_count = tes4.subrecord_count;

        self.seen_tes4 = true;
        self.offset = record_end;
        self.next_record_seq = 1;
        self.total_declared_decoded_bytes = self
            .total_declared_decoded_bytes
            .checked_add(payload_len)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, rec_off))?;

        Ok(StepOutcome::Event(WalkEvent::Record(RecordEvent {
            seq: 0,
            parent_group_id: None,
            depth: 0,
            header_span: ByteSpan::new(rec_off, RECORD_HEADER_SIZE),
            payload_span: ByteSpan::new(payload_offset, payload_len),
            header,
            payload: RecordPayload::Uncompressed {
                layout: UncompressedLayout::Subrecords { count: sub_count },
            },
            semantics: RecordSemantics::FileHeader,
            tes4: Some(Box::new(tes4)),
        })))
    }

    fn step_group(
        &mut self,
        group: GroupHeader,
        container_end: u64,
        group_ctx: Option<GroupContext>,
    ) -> Result<StepOutcome, FormatError> {
        let grp_off = self.offset;
        let grp_len = group.size as u64;
        if grp_len < GROUP_HEADER_SIZE {
            return Err(
                FormatError::malformed(ErrorKind::MalformedGroupSize, grp_off)
                    .with_group(group_ctx)
                    .with_counts(GROUP_HEADER_SIZE, grp_len),
            );
        }

        let group_end = grp_off.checked_add(grp_len).ok_or_else(|| {
            FormatError::malformed(ErrorKind::OffsetOverflow, grp_off).with_group(group_ctx)
        })?;

        if group_end > container_end {
            let kind = if group_ctx.is_some() {
                ErrorKind::GroupExceedsParent
            } else {
                ErrorKind::TruncatedGroup
            };
            return Err(FormatError::malformed(kind, grp_off)
                .with_group(group_ctx)
                .with_counts(grp_len, container_end.saturating_sub(grp_off)));
        }

        let next_depth = self.current_depth();
        if next_depth >= self.limits.max_group_depth {
            return Err(FormatError::limit(ErrorKind::GroupDepthExceeded, grp_off)
                .with_group(group_ctx)
                .with_counts(self.limits.max_group_depth as u64, next_depth as u64 + 1));
        }
        if self.group_count >= self.limits.max_total_groups {
            return Err(FormatError::limit(ErrorKind::GroupCountExceeded, grp_off)
                .with_group(group_ctx)
                .with_counts(self.limits.max_total_groups, self.group_count + 1));
        }

        let group_id = self.next_group_id;
        let parent_group_id = self.current_parent_group_id();
        self.next_group_id += 1;
        self.group_count += 1;

        let new_depth_count = next_depth + 1;
        if new_depth_count > self.max_group_depth_seen {
            self.max_group_depth_seen = new_depth_count;
        }
        if group.is_unknown_semantics() {
            self.unknown_group_type_count += 1;
        }

        self.group_stack.push(ActiveGroup {
            group_id,
            parent_group_id,
            depth: next_depth,
            header_offset: grp_off,
            end_offset: group_end,
            header: group,
        });

        self.offset = grp_off
            .checked_add(GROUP_HEADER_SIZE)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, grp_off))?;

        Ok(StepOutcome::Event(WalkEvent::BeginGroup(BeginGroupEvent {
            group_id,
            parent_group_id,
            depth: next_depth,
            header_span: ByteSpan::new(grp_off, GROUP_HEADER_SIZE),
            total_span: ByteSpan::new(grp_off, grp_len),
            header: group,
        })))
    }

    fn step_record(
        &mut self,
        header: crate::types::RecordHeader,
        window_start: u64,
        window: &[u8],
        container_end: u64,
        group_ctx: Option<GroupContext>,
    ) -> Result<StepOutcome, FormatError> {
        let rec_off = self.offset;
        let seq = self.next_record_seq;
        let payload_offset = rec_off.checked_add(RECORD_HEADER_SIZE).ok_or_else(|| {
            FormatError::malformed(ErrorKind::OffsetOverflow, rec_off)
                .with_group(group_ctx)
                .with_record_seq(Some(seq))
        })?;
        let payload_len = header.data_size as u64;
        let record_end = payload_offset.checked_add(payload_len).ok_or_else(|| {
            FormatError::malformed(ErrorKind::OffsetOverflow, rec_off)
                .with_group(group_ctx)
                .with_record_seq(Some(seq))
        })?;

        if record_end > container_end {
            let kind = if group_ctx.is_some() && record_end <= self.total_len {
                ErrorKind::RecordExceedsParent
            } else {
                ErrorKind::TruncatedPayload
            };
            return Err(FormatError::malformed(kind, rec_off)
                .with_group(group_ctx)
                .with_record_seq(Some(seq))
                .with_counts(payload_len, container_end.saturating_sub(payload_offset)));
        }

        if seq >= self.limits.max_total_records {
            return Err(FormatError::limit(ErrorKind::RecordCountExceeded, rec_off)
                .with_group(group_ctx)
                .with_record_seq(Some(seq))
                .with_counts(self.limits.max_total_records, seq + 1));
        }

        if header.is_compressed() {
            if payload_len <= 4 {
                return Err(
                    FormatError::malformed(ErrorKind::CompressedHeaderTooSmall, rec_off)
                        .with_group(group_ctx)
                        .with_record_seq(Some(seq))
                        .with_counts(5, payload_len),
                );
            }
            if payload_len > self.limits.max_single_record_bytes {
                return Err(FormatError::limit(ErrorKind::OversizedRecord, rec_off)
                    .with_group(group_ctx)
                    .with_record_seq(Some(seq))
                    .with_counts(self.limits.max_single_record_bytes, payload_len));
            }
            let prefix = match Self::window_slice(window_start, window, payload_offset, 4)? {
                Ok(s) => s,
                Err(need) => return Ok(StepOutcome::NeedMoreBytes(need)),
            };
            let declared = read_u32_le(prefix, payload_offset)
                .map_err(|e| e.with_group(group_ctx).with_record_seq(Some(seq)))?;
            let declared_u64 = declared as u64;
            if declared_u64 > self.limits.max_single_record_bytes {
                return Err(FormatError::limit(ErrorKind::OversizedRecord, rec_off)
                    .with_group(group_ctx)
                    .with_record_seq(Some(seq))
                    .with_counts(self.limits.max_single_record_bytes, declared_u64));
            }
            if declared_u64
                > self
                    .limits
                    .max_total_decoded_bytes
                    .saturating_sub(self.total_declared_decoded_bytes)
            {
                return Err(
                    FormatError::limit(ErrorKind::TotalDecodedBytesExceeded, rec_off)
                        .with_group(group_ctx)
                        .with_record_seq(Some(seq))
                        .with_counts(
                            self.limits.max_total_decoded_bytes,
                            self.total_declared_decoded_bytes
                                .saturating_add(declared_u64),
                        ),
                );
            }

            let stream_offset = payload_offset
                .checked_add(4)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, payload_offset))?;
            let stream_len = payload_len - 4;

            self.compressed_record_count += 1;
            self.total_compressed_stream_bytes = self
                .total_compressed_stream_bytes
                .checked_add(stream_len)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, stream_offset))?;
            self.total_declared_decoded_bytes = self
                .total_declared_decoded_bytes
                .checked_add(declared_u64)
                .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, rec_off))?;
            self.next_record_seq += 1;
            self.offset = record_end;

            return Ok(StepOutcome::Event(WalkEvent::Record(RecordEvent {
                seq,
                parent_group_id: self.current_parent_group_id(),
                depth: self.current_depth(),
                header_span: ByteSpan::new(rec_off, RECORD_HEADER_SIZE),
                payload_span: ByteSpan::new(payload_offset, payload_len),
                header,
                payload: RecordPayload::Compressed(CompressedEnvelope {
                    declared_uncompressed_size: declared,
                    stream_span: ByteSpan::new(stream_offset, stream_len),
                }),
                semantics: RecordSemantics::UnknownSchema,
                tes4: None,
            })));
        }

        if payload_len > self.limits.max_single_record_bytes {
            return Err(FormatError::limit(ErrorKind::OversizedRecord, rec_off)
                .with_group(group_ctx)
                .with_record_seq(Some(seq))
                .with_counts(self.limits.max_single_record_bytes, payload_len));
        }
        if payload_len
            > self
                .limits
                .max_total_decoded_bytes
                .saturating_sub(self.total_declared_decoded_bytes)
        {
            return Err(
                FormatError::limit(ErrorKind::TotalDecodedBytesExceeded, rec_off)
                    .with_group(group_ctx)
                    .with_record_seq(Some(seq))
                    .with_counts(
                        self.limits.max_total_decoded_bytes,
                        self.total_declared_decoded_bytes
                            .saturating_add(payload_len),
                    ),
            );
        }

        let layout = match self.policy {
            SubrecordPolicy::Deferred => UncompressedLayout::Unchecked,
            SubrecordPolicy::Strict | SubrecordPolicy::AllowOpaque => {
                if payload_len == 0 {
                    UncompressedLayout::Subrecords { count: 0 }
                } else {
                    let payload_bytes = match Self::window_slice(
                        window_start,
                        window,
                        payload_offset,
                        payload_len,
                    )? {
                        Ok(s) => s,
                        Err(need) => return Ok(StepOutcome::NeedMoreBytes(need)),
                    };
                    match validate_subrecords(payload_bytes, payload_offset) {
                        Ok(count) => UncompressedLayout::Subrecords { count },
                        Err(err) => {
                            if self.policy == SubrecordPolicy::Strict {
                                return Err(err.with_group(group_ctx).with_record_seq(Some(seq)));
                            }
                            self.opaque_record_count += 1;
                            UncompressedLayout::Opaque
                        }
                    }
                }
            }
        };

        self.total_declared_decoded_bytes = self
            .total_declared_decoded_bytes
            .checked_add(payload_len)
            .ok_or_else(|| FormatError::malformed(ErrorKind::OffsetOverflow, rec_off))?;
        self.next_record_seq += 1;
        self.offset = record_end;

        Ok(StepOutcome::Event(WalkEvent::Record(RecordEvent {
            seq,
            parent_group_id: self.current_parent_group_id(),
            depth: self.current_depth(),
            header_span: ByteSpan::new(rec_off, RECORD_HEADER_SIZE),
            payload_span: ByteSpan::new(payload_offset, payload_len),
            header,
            payload: RecordPayload::Uncompressed { layout },
            semantics: RecordSemantics::UnknownSchema,
            tes4: None,
        })))
    }
}

pub fn walk_plugin<F>(
    input: &[u8],
    limits: Limits,
    policy: SubrecordPolicy,
    mut on_event: F,
) -> Result<WalkSummary, FormatError>
where
    F: FnMut(&WalkEvent) -> Result<(), FormatError>,
{
    let total_len = input.len() as u64;
    let mut parser = PluginParser::new(total_len, limits, policy);
    let mut tes4_out = None;

    loop {
        match parser.next_step(0, input)? {
            StepOutcome::Event(ev) => {
                if let WalkEvent::Record(ref rec) = ev {
                    if let Some(ref t) = rec.tes4 {
                        tes4_out = Some((**t).clone());
                    }
                }
                on_event(&ev)?;
            }
            StepOutcome::NeedMoreBytes(need) => {
                return Err(
                    FormatError::malformed(ErrorKind::TruncatedPayload, need.offset)
                        .with_counts(need.min_bytes, need.available),
                );
            }
            StepOutcome::Finished => break,
        }
    }

    let tes4 = tes4_out.ok_or_else(|| FormatError::malformed(ErrorKind::InvalidTes4Header, 0))?;

    Ok(WalkSummary {
        input_bytes: total_len,
        record_count: parser.record_count(),
        group_count: parser.group_count(),
        compressed_record_count: parser.compressed_record_count(),
        total_compressed_stream_bytes: parser.total_compressed_stream_bytes(),
        total_declared_decoded_bytes: parser.total_declared_decoded_bytes(),
        max_group_depth_seen: parser.max_group_depth_seen(),
        unknown_group_type_count: parser.unknown_group_type_count(),
        opaque_record_count: parser.opaque_record_count(),
        tes4,
    })
}
