use crate::Error;
use ck_edit::Editor;
use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned, SpanSpace};
use ck_session::View;
use ck_store::ContributionKind;
use ck_validate::Scope;

pub(crate) fn patches(
    e: &Editor<'_>,
    source: &ck_io::MemorySource,
) -> Result<Vec<(usize, u32)>, Error> {
    let bytes = source.as_slice();
    let base = e.base();
    let reg = base.registry();
    let mut patches = Vec::with_capacity(e.change_count());
    for c in e.changes() {
        let v = reg.version(c.version).map_err(|_| Error::InvalidChange)?;
        let row = base
            .forms()
            .iter()
            .position(|r| r.handle == c.form)
            .ok_or(Error::InvalidChange)?;
        let form = &base.forms()[row];
        let slots = base.slots_at(row).ok_or(Error::InvalidChange)?;
        if form.winner.active_version() != Some(c.version)
            || v.form_handle != c.form
            || reg
                .form(c.form)
                .map_err(|_| Error::InvalidChange)?
                .versions
                .as_slice()
                != [c.version]
            || v.contribution_kind != ContributionKind::InitialOwnDefinition
            || v.plugin_idx != e.active_file()
            || v.namespace_idx != e.active_file()
            || form.scope != Scope::PartialFormList
            || v.record_type().0 != *b"FLST"
            || v.raw_header.internal_version != 131
            || v.is_compressed
            || v.raw_flags().raw() != 0
            || slots.get(c.index) != Some(&c.before)
            || (!slots.contains(&c.after)
                && c.after
                    .target
                    .physical()
                    .and_then(|h| reg.version(h).ok())
                    .and_then(|t| e.remapped_slot(c.form, t.form_handle).ok())
                    != Some(c.after))
            || e.projected_slot(c.form, c.index) != Ok(c.after)
        {
            return Err(Error::InvalidChange);
        }
        let facts = v.retained_fields.as_ref().ok_or(Error::InvalidChange)?;
        let RecordBodyOwned::Parsed { entries, .. } = &facts.body else {
            return Err(Error::InvalidChange);
        };
        let payload = usize::try_from(v.payload_span.offset).map_err(|_| Error::InvalidChange)?;
        let limit = usize::try_from(v.payload_span.checked_end().ok_or(Error::InvalidChange)?)
            .map_err(|_| Error::InvalidChange)?;
        let body = bytes.get(payload..limit).ok_or(Error::InvalidChange)?;
        let id = &reg
            .plugin(e.active_file())
            .ok_or(Error::Binding)?
            .source_identity;
        if slots.len() != entries.len() || slots.len().checked_mul(10) != Some(body.len()) {
            return Err(Error::Unsupported);
        }
        for ((slot, entry), chunk) in slots.iter().zip(entries).zip(body.chunks_exact(10)) {
            let FieldEntryOwned::Known {
                framing,
                value: FieldValueOwned::FormIdRef(value),
                ..
            } = entry
            else {
                return Err(Error::Unsupported);
            };
            if framing.tag.0 != *b"LNAM"
                || framing.data_span.len != 4
                || value.raw.raw() != slot.raw
                || framing.space
                    != (SpanSpace::SourceFile {
                        source_instance: id.instance_id(),
                        source_generation: id.generation(),
                    })
                || chunk[..6] != *b"LNAM\x04\0"
                || chunk[6..] != slot.raw.to_le_bytes()
            {
                return Err(Error::Unsupported);
            }
        }
        let offset = payload + c.index * 10 + 6;
        let FieldEntryOwned::Known { framing, .. } = &entries[c.index] else {
            return Err(Error::InvalidChange);
        };
        if offset as u64 != c.file_offset
            || framing.data_span.offset != c.file_offset
            || c.before.raw == c.after.raw
        {
            return Err(Error::InvalidChange);
        }
        patches.push((offset, c.after.raw));
    }
    for c in e.glob_changes() {
        let v = reg.version(c.version).map_err(|_| Error::InvalidChange)?;
        let row = e.form_row(c.form).map_err(|_| Error::InvalidChange)?;
        let state = &base.forms()[row];
        let revision = reg
            .plugin(e.active_file())
            .and_then(|p| p.revision)
            .ok_or(Error::Binding)?;
        let proof = ck_edit::prove_glob(base, row, c.form, source, revision)
            .map_err(|_| Error::InvalidChange)?;
        let body = v
            .payload_span
            .slice(0, bytes)
            .map_err(|_| Error::InvalidChange)?;
        if state.winner.active_version() != Some(c.version)
            || v.plugin_idx != e.active_file()
            || v.form_handle != c.form
            || proof.original() != c.before
            || c.before == c.after
            || proof.file_offset() != c.file_offset
        {
            return Err(Error::InvalidChange);
        }
        verify_glob_body(body, v.payload_span.offset, c.before, c.file_offset)?;
        patches.push((
            usize::try_from(c.file_offset).map_err(|_| Error::InvalidChange)?,
            c.after,
        ));
    }
    for c in e.fact_changes() {
        let v = reg.version(c.version).map_err(|_| Error::InvalidChange)?;
        let row = e.form_row(c.form).map_err(|_| Error::InvalidChange)?;
        let state = &base.forms()[row];
        let revision = reg
            .plugin(e.active_file())
            .and_then(|p| p.revision)
            .ok_or(Error::Binding)?;
        let proof = ck_edit::prove_fact(base, row, c.form, source, revision)
            .map_err(|_| Error::InvalidChange)?;
        if state.winner.active_version() != Some(c.version)
            || v.plugin_idx != e.active_file()
            || v.form_handle != c.form
            || proof.original() != c.before
            || c.before == c.after
            || proof.file_offset() != c.file_offset
        {
            return Err(Error::InvalidChange);
        }
        patches.push((
            usize::try_from(c.file_offset).map_err(|_| Error::InvalidChange)?,
            c.after,
        ));
    }
    for c in e.avif_changes() {
        let v = reg.version(c.version).map_err(|_| Error::InvalidChange)?;
        let row = e.form_row(c.form).map_err(|_| Error::InvalidChange)?;
        let state = &base.forms()[row];
        let revision = reg
            .plugin(e.active_file())
            .and_then(|p| p.revision)
            .ok_or(Error::Binding)?;
        let proof = ck_edit::prove_avif(base, row, c.form, c.field, source, revision)
            .map_err(|_| Error::InvalidChange)?;
        if state.winner.active_version() != Some(c.version)
            || v.plugin_idx != e.active_file()
            || v.form_handle != c.form
            || proof.field() != c.field
            || proof.original() != c.before
            || c.before == c.after
            || proof.file_offset() != c.file_offset
        {
            return Err(Error::InvalidChange);
        }
        patches.push((
            usize::try_from(c.file_offset).map_err(|_| Error::InvalidChange)?,
            c.after,
        ));
    }
    for c in e.kywd_changes() {
        let v = reg.version(c.version).map_err(|_| Error::InvalidChange)?;
        let row = e.form_row(c.form).map_err(|_| Error::InvalidChange)?;
        let state = &base.forms()[row];
        let revision = reg
            .plugin(e.active_file())
            .and_then(|p| p.revision)
            .ok_or(Error::Binding)?;
        let proof = ck_edit::prove_kywd(base, row, c.form, c.field, source, revision)
            .map_err(|_| Error::InvalidChange)?;
        let body = v
            .payload_span
            .slice(0, bytes)
            .map_err(|_| Error::InvalidChange)?;
        if state.winner.active_version() != Some(c.version)
            || v.plugin_idx != e.active_file()
            || v.form_handle != c.form
            || proof.field() != c.field
            || proof.original() != c.before
            || c.before == c.after
            || proof.file_offset() != c.file_offset
        {
            return Err(Error::InvalidChange);
        }
        verify_kywd_body(
            body,
            v.payload_span.offset,
            c.field,
            c.before,
            c.file_offset,
        )?;
        patches.push((
            usize::try_from(c.file_offset).map_err(|_| Error::InvalidChange)?,
            c.after,
        ));
    }
    for c in e.gmst_changes() {
        let v = reg.version(c.version).map_err(|_| Error::InvalidChange)?;
        let row = e.form_row(c.form).map_err(|_| Error::InvalidChange)?;
        let state = &base.forms()[row];
        let revision = reg
            .plugin(e.active_file())
            .and_then(|p| p.revision)
            .ok_or(Error::Binding)?;
        let proof = ck_edit::prove_gmst(base, row, c.form, source, revision)
            .map_err(|_| Error::InvalidChange)?;
        let body = v
            .payload_span
            .slice(0, bytes)
            .map_err(|_| Error::InvalidChange)?;
        if state.winner.active_version() != Some(c.version)
            || v.plugin_idx != e.active_file()
            || v.form_handle != c.form
            || proof.kind() != c.kind
            || proof.original() != c.before
            || c.before == c.after
            || proof.file_offset() != c.file_offset
        {
            return Err(Error::InvalidChange);
        }
        verify_gmst_body(body, v.payload_span.offset, c.kind, c.before, c.file_offset)?;
        patches.push((
            usize::try_from(c.file_offset).map_err(|_| Error::InvalidChange)?,
            c.after,
        ));
    }
    finalize_patches(&mut patches)?;
    Ok(patches)
}

fn verify_kywd_body(
    body: &[u8],
    payload_offset: u64,
    field: ck_edit::KywdField,
    expected_before: u32,
    expected_offset: u64,
) -> Result<(), Error> {
    if body.len() < 18 || &body[..4] != b"EDID" {
        return Err(Error::InvalidChange);
    }
    let start = 6 + usize::from(u16::from_le_bytes([body[4], body[5]]));
    let rest = body.get(start..).ok_or(Error::InvalidChange)?;
    let target = match rest.len() {
        10 => {
            let tag = match field {
                ck_edit::KywdField::Cnam => b"CNAM\x04\0",
                ck_edit::KywdField::Tnam => b"TNAM\x04\0",
            };
            if &rest[..6] != tag {
                return Err(Error::InvalidChange);
            }
            start + 6
        }
        20 => {
            if &rest[..6] != b"CNAM\x04\0" || &rest[10..16] != b"TNAM\x04\0" {
                return Err(Error::InvalidChange);
            }
            match field {
                ck_edit::KywdField::Cnam => start + 6,
                ck_edit::KywdField::Tnam => start + 16,
            }
        }
        _ => return Err(Error::InvalidChange),
    };
    if body[target..target + 4] != expected_before.to_le_bytes()
        || payload_offset.checked_add(target as u64) != Some(expected_offset)
    {
        return Err(Error::InvalidChange);
    }
    Ok(())
}

fn verify_gmst_body(
    body: &[u8],
    payload_offset: u64,
    kind: ck_edit::GmstNumericKind,
    expected_before: u32,
    expected_offset: u64,
) -> Result<(), Error> {
    if body.len() < 19 || &body[..4] != b"EDID" {
        return Err(Error::InvalidChange);
    }
    let edid_len = usize::from(u16::from_le_bytes([body[4], body[5]]));
    if edid_len < 3 {
        return Err(Error::InvalidChange);
    }
    let start = 6 + edid_len;
    let edid = body.get(6..start).ok_or(Error::InvalidChange)?;
    let expected_prefix = match kind {
        ck_edit::GmstNumericKind::Float => b'f',
        ck_edit::GmstNumericKind::IntegerI => b'i',
        ck_edit::GmstNumericKind::IntegerU => b'u',
    };
    if edid[edid_len - 1] != 0
        || edid[..edid_len - 1].contains(&0)
        || !edid[..edid_len - 1].is_ascii()
        || edid[0] != expected_prefix
        || body.len() != start + 10
        || &body[start..start + 6] != b"DATA\x04\0"
        || body[start + 6..] != expected_before.to_le_bytes()
        || payload_offset.checked_add((start + 6) as u64) != Some(expected_offset)
    {
        return Err(Error::InvalidChange);
    }
    Ok(())
}

fn verify_glob_body(
    body: &[u8],
    payload_offset: u64,
    expected_before: u32,
    expected_offset: u64,
) -> Result<(), Error> {
    if body.len() < 18 || &body[..4] != b"EDID" {
        return Err(Error::InvalidChange);
    }
    let start = 6 + usize::from(u16::from_le_bytes([body[4], body[5]]));
    if body.len() != start + 10
        || &body[start..start + 6] != b"FLTV\x04\0"
        || body[start + 6..] != expected_before.to_le_bytes()
        || payload_offset.checked_add((start + 6) as u64) != Some(expected_offset)
    {
        return Err(Error::InvalidChange);
    }
    Ok(())
}

fn finalize_patches(patches: &mut [(usize, u32)]) -> Result<(), Error> {
    patches.sort_unstable_by_key(|x| x.0);
    if patches
        .windows(2)
        .any(|p| p[0].0.saturating_add(4) > p[1].0)
    {
        return Err(Error::InvalidChange);
    }
    Ok(())
}

pub(crate) fn projection(
    e: &Editor<'_>,
    out: &View,
    source: &ck_io::MemorySource,
) -> Result<(), Error> {
    let before = e.base();

    let mut globs = e.glob_changes().peekable();
    let mut facts = e.fact_changes().peekable();
    let mut avifs = e.avif_changes().peekable();
    let mut kywds = e.kywd_changes().peekable();
    let mut gmsts = e.gmst_changes().peekable();
    let original_plugins = before.registry().plugins();
    let new_plugins = out.registry().plugins();
    if original_plugins.len() != new_plugins.len() {
        return Err(Error::Mismatch);
    }
    for (a, b) in original_plugins.iter().zip(new_plugins) {
        if a.key != b.key
            || a.idx != b.idx
            || a.plan_index != b.plan_index
            || a.slot.class() != b.slot.class()
            || a.slot.slot_index() != b.slot.slot_index()
            || a.role.is_active != b.role.is_active
            || a.role.is_effective_master != b.role.is_effective_master
            || a.role.is_base_master != b.role.is_base_master
            || a.role.slot_class != b.role.slot_class
            || a.revision != b.revision
            || a.header_flags != b.header_flags
            || a.hedr != b.hedr
            || (a.idx != e.active_file() && a.source_identity != b.source_identity)
        {
            return Err(Error::Mismatch);
        }
    }
    if before.forms().len() != out.forms().len() {
        return Err(Error::Mismatch);
    }
    for (i, (a, b)) in before.forms().iter().zip(out.forms()).enumerate() {
        let r = before.registry();
        let s = out.registry();
        let ka = r.form(a.handle).map_err(|_| Error::Mismatch)?;
        let kb = s.form(b.handle).map_err(|_| Error::Mismatch)?;
        if ka.stable_key != kb.stable_key
            || a.scope != b.scope
            || a.usage != b.usage
            || ka.versions.len() != kb.versions.len()
        {
            return Err(Error::Mismatch);
        }

        if std::mem::discriminant(&a.winner) != std::mem::discriminant(&b.winner)
            || a.winner.authority() != b.winner.authority()
        {
            return Err(Error::Mismatch);
        }
        let chosen = |w: &ck_store::WinnerOutcome| match w {
            ck_store::WinnerOutcome::Deleted { tombstone, .. } => Some(*tombstone),
            _ => w.active_version(),
        };
        if let (Some(x), Some(y)) = (chosen(&a.winner), chosen(&b.winner)) {
            let x = r.version(x).map_err(|_| Error::Mismatch)?;
            let y = s.version(y).map_err(|_| Error::Mismatch)?;
            if x.plugin_idx != y.plugin_idx
                || x.raw_header != y.raw_header
                || x.record_seq != y.record_seq
                || x.contribution_kind != y.contribution_kind
            {
                return Err(Error::Mismatch);
            }
        }
        if let Some(c) = globs.next_if(|c| c.form == a.handle) {
            let revision = s
                .plugin(e.active_file())
                .and_then(|p| p.revision)
                .ok_or(Error::Mismatch)?;
            let proof = ck_edit::prove_glob(out, i, b.handle, source, revision)
                .map_err(|_| Error::Mismatch)?;
            if proof.original() != c.after || proof.file_offset() != c.file_offset {
                return Err(Error::Mismatch);
            }
        }
        while let Some(c) = facts.next_if(|c| c.form == a.handle) {
            let revision = s
                .plugin(e.active_file())
                .and_then(|p| p.revision)
                .ok_or(Error::Mismatch)?;
            let proof = ck_edit::prove_fact(out, i, b.handle, source, revision)
                .map_err(|_| Error::Mismatch)?;
            if proof.original() != c.after || proof.file_offset() != c.file_offset {
                return Err(Error::Mismatch);
            }
        }
        while let Some(c) = avifs.next_if(|c| c.form == a.handle) {
            let revision = s
                .plugin(e.active_file())
                .and_then(|p| p.revision)
                .ok_or(Error::Mismatch)?;
            let proof = ck_edit::prove_avif(out, i, b.handle, c.field, source, revision)
                .map_err(|_| Error::Mismatch)?;
            if proof.original() != c.after || proof.file_offset() != c.file_offset {
                return Err(Error::Mismatch);
            }
        }
        while let Some(c) = kywds.next_if(|c| c.form == a.handle) {
            let revision = s
                .plugin(e.active_file())
                .and_then(|p| p.revision)
                .ok_or(Error::Mismatch)?;
            let proof = ck_edit::prove_kywd(out, i, b.handle, c.field, source, revision)
                .map_err(|_| Error::Mismatch)?;
            if proof.original() != c.after || proof.file_offset() != c.file_offset {
                return Err(Error::Mismatch);
            }
        }
        if let Some(c) = gmsts.next_if(|c| c.form == a.handle) {
            let revision = s
                .plugin(e.active_file())
                .and_then(|p| p.revision)
                .ok_or(Error::Mismatch)?;
            let proof = ck_edit::prove_gmst(out, i, b.handle, source, revision)
                .map_err(|_| Error::Mismatch)?;
            if proof.kind() != c.kind
                || proof.original() != c.after
                || proof.file_offset() != c.file_offset
            {
                return Err(Error::Mismatch);
            }
        }
        let old = before.slots_at(i).ok_or(Error::Mismatch)?;
        let new = out.slots_at(i).ok_or(Error::Mismatch)?;
        if old.len() != new.len() {
            return Err(Error::Mismatch);
        }
        for (idx, actual) in new.iter().enumerate() {
            let want = e
                .projected_slot(a.handle, idx)
                .map_err(|_| Error::Mismatch)?;
            let (Some(x), Some(y)) = (want.target.physical(), actual.target.physical()) else {
                if want == *actual {
                    continue;
                }
                return Err(Error::Mismatch);
            };
            let x = r.version(x).map_err(|_| Error::Mismatch)?;
            let y = s.version(y).map_err(|_| Error::Mismatch)?;
            if want.raw != actual.raw
                || x.plugin_idx != y.plugin_idx
                || x.raw_form_id() != y.raw_form_id()
                || r.form(x.form_handle)
                    .map_err(|_| Error::Mismatch)?
                    .stable_key
                    != s.form(y.form_handle)
                        .map_err(|_| Error::Mismatch)?
                        .stable_key
            {
                return Err(Error::Mismatch);
            }
        }
    }
    if facts.next().is_some()
        || avifs.next().is_some()
        || globs.next().is_some()
        || kywds.next().is_some()
        || gmsts.next().is_some()
    {
        return Err(Error::Mismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{finalize_patches, verify_glob_body, verify_gmst_body, verify_kywd_body};
    use crate::Error;
    use ck_edit::{GmstNumericKind, KywdField};

    #[test]
    fn glob_body_rejects_wrong_expected_bits_and_offset() {
        let mut body = Vec::new();
        body.extend_from_slice(b"EDID");
        body.extend_from_slice(&7u16.to_le_bytes());
        body.extend_from_slice(b"Scalar\0");
        body.extend_from_slice(b"FLTV");
        body.extend_from_slice(&4u16.to_le_bytes());
        body.extend_from_slice(&0x3f800000u32.to_le_bytes());
        let payload_offset = 100u64;
        let fltv_offset = payload_offset + 6 + 7 + 6;
        assert!(verify_glob_body(&body, payload_offset, 0x3f800000, fltv_offset).is_ok());
        assert!(matches!(
            verify_glob_body(&body, payload_offset, 0x3f800001, fltv_offset),
            Err(Error::InvalidChange)
        ));
        assert!(matches!(
            verify_glob_body(&body, payload_offset, 0x3f800000, fltv_offset + 1),
            Err(Error::InvalidChange)
        ));
        assert!(matches!(
            verify_glob_body(&body, u64::MAX - 4, 0x3f800000, fltv_offset),
            Err(Error::InvalidChange)
        ));
    }

    #[test]
    fn finalize_patches_rejects_overlap_and_accepts_adjacent() {
        assert!(finalize_patches(&mut [(20, 1), (24, 2)]).is_ok());
        for mut bad in [[(20, 1), (20, 2)], [(20, 1), (22, 2)], [(23, 2), (20, 1)]] {
            assert!(matches!(
                finalize_patches(&mut bad),
                Err(Error::InvalidChange)
            ));
        }
    }

    #[test]
    fn kywd_body_verifies_single_and_dual_and_rejects_mismatch() {
        let mut dual = Vec::new();
        dual.extend_from_slice(b"EDID");
        dual.extend_from_slice(&5u16.to_le_bytes());
        dual.extend_from_slice(b"Kw01\0");
        dual.extend_from_slice(b"CNAM");
        dual.extend_from_slice(&4u16.to_le_bytes());
        dual.extend_from_slice(&0x00ff_ffffu32.to_le_bytes());
        dual.extend_from_slice(b"TNAM");
        dual.extend_from_slice(&4u16.to_le_bytes());
        dual.extend_from_slice(&0x0000_0005u32.to_le_bytes());
        let base = 200u64;
        let cnam_off = base + 6 + 5 + 6;
        let tnam_off = cnam_off + 10;
        assert!(verify_kywd_body(&dual, base, KywdField::Cnam, 0x00ff_ffff, cnam_off).is_ok());
        assert!(verify_kywd_body(&dual, base, KywdField::Tnam, 0x0000_0005, tnam_off).is_ok());
        assert!(matches!(
            verify_kywd_body(&dual, base, KywdField::Cnam, 0x00ff_fffe, cnam_off),
            Err(Error::InvalidChange)
        ));
        assert!(matches!(
            verify_kywd_body(&dual, base, KywdField::Tnam, 0x0000_0005, tnam_off + 1),
            Err(Error::InvalidChange)
        ));
        assert!(matches!(
            verify_kywd_body(&dual, u64::MAX - 4, KywdField::Cnam, 0x00ff_ffff, cnam_off),
            Err(Error::InvalidChange)
        ));
        let cnam_only = &dual[..dual.len() - 10];
        assert!(verify_kywd_body(cnam_only, base, KywdField::Cnam, 0x00ff_ffff, cnam_off).is_ok());
        assert!(matches!(
            verify_kywd_body(cnam_only, base, KywdField::Tnam, 0x00ff_ffff, cnam_off),
            Err(Error::InvalidChange)
        ));
        let mut tnam_only = Vec::new();
        tnam_only.extend_from_slice(&dual[..11]);
        tnam_only.extend_from_slice(&dual[21..]);
        assert!(verify_kywd_body(&tnam_only, base, KywdField::Tnam, 0x0000_0005, cnam_off).is_ok());
        assert!(matches!(
            verify_kywd_body(&tnam_only, base, KywdField::Cnam, 0x0000_0005, cnam_off),
            Err(Error::InvalidChange)
        ));
        let mut reversed = Vec::new();
        reversed.extend_from_slice(&dual[..11]);
        reversed.extend_from_slice(&dual[21..]);
        reversed.extend_from_slice(&dual[11..21]);
        assert!(matches!(
            verify_kywd_body(&reversed, base, KywdField::Tnam, 0x0000_0005, cnam_off),
            Err(Error::InvalidChange)
        ));
    }

    #[test]
    fn gmst_body_verifies_supported_prefixes_and_rejects_invalid() {
        let make = |edid: &[u8], raw: u32| {
            let mut body = Vec::new();
            body.extend_from_slice(b"EDID");
            body.extend_from_slice(&(edid.len() as u16).to_le_bytes());
            body.extend_from_slice(edid);
            body.extend_from_slice(b"DATA");
            body.extend_from_slice(&4u16.to_le_bytes());
            body.extend_from_slice(&raw.to_le_bytes());
            body
        };
        let base = 300u64;
        for (edid, kind, wrong_kind) in [
            (
                b"fVal\0".as_slice(),
                GmstNumericKind::Float,
                GmstNumericKind::IntegerI,
            ),
            (
                b"iVal\0".as_slice(),
                GmstNumericKind::IntegerI,
                GmstNumericKind::IntegerU,
            ),
            (
                b"uVal\0".as_slice(),
                GmstNumericKind::IntegerU,
                GmstNumericKind::Float,
            ),
        ] {
            let body = make(edid, 0x8000_0000);
            let off = base + 6 + edid.len() as u64 + 6;
            assert!(verify_gmst_body(&body, base, kind, 0x8000_0000, off).is_ok());
            assert!(matches!(
                verify_gmst_body(&body, base, wrong_kind, 0x8000_0000, off),
                Err(Error::InvalidChange)
            ));
            assert!(matches!(
                verify_gmst_body(&body, base, kind, 0x8000_0001, off),
                Err(Error::InvalidChange)
            ));
            assert!(matches!(
                verify_gmst_body(&body, base, kind, 0x8000_0000, off + 1),
                Err(Error::InvalidChange)
            ));
            assert!(matches!(
                verify_gmst_body(&body, u64::MAX - 4, kind, 0x8000_0000, off),
                Err(Error::InvalidChange)
            ));
        }
        for bad in [
            make(b"sVal\0", 0),
            make(b"FVal\0", 0),
            make(b"f\0", 0),
            make(b"fVal", 0),
            make(b"fA\0B\0", 0),
            make(b"f\x80\0", 0),
        ] {
            let off = base + bad.len() as u64 - 4;
            assert!(matches!(
                verify_gmst_body(&bad, base, GmstNumericKind::Float, 0, off),
                Err(Error::InvalidChange)
            ));
        }
    }
}
