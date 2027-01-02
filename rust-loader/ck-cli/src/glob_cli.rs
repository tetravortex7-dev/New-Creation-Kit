use crate::{catalog_cli::parse_form_spec, document_cli::parse_revision};
use ck_document::{
    CancelControl, Command, Document, Error, OpenRequest, PluginInput, TypedInspectionPayload,
};

pub fn saved(count: usize) -> String {
    if count == 0 {
        String::new()
    } else {
        format!(" changed_globs={count}")
    }
}

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = &tokens[0];
    let set = action == "set-glob-fltv";
    if tokens.len() != 3 + usize::from(set) {
        return Err(Error::InvalidSelection("usage: glob-fltv <gen>:<seq> <ns>:<hex> or set-glob-fltv <gen>:<seq> <ns>:<hex> <8hex>".into()));
    }
    let revision = parse_revision(doc, &tokens[1])?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(&tokens[2])?;
    let selection = doc.resolve_selection_by_key(&revision, ns, id)?;
    let form = selection.handle();
    let bits = if set {
        let bits = parse_bits(&tokens[3])?;
        doc.execute(Command::SetGlobFltv {
            revision,
            form,
            bits,
        })?;
        bits
    } else {
        doc.projected_glob_fltv(&revision, form)?
    };
    let pending = doc.glob_changes().iter().find(|c| c.form == form);
    let original = pending.map_or(bits, |c| c.before);
    let status = doc.status();
    let line = format!(
        "cmd={action} status=ok generation={} edit_sequence={} form={}:{:06X} original_bits={original:08X} effective_bits={bits:08X} pending={} dirty={} changes={} changed_slots={} changed_globs={} undo_depth={} redo_depth={}",
        status.generation,
        status.edit_sequence,
        selection.namespace(),
        selection.local_id(),
        pending.is_some(),
        status.is_dirty,
        status.change_count,
        doc.changes().len(),
        doc.glob_changes().len(),
        status.undo_depth,
        status.redo_depth,
    );
    Ok(vec![line])
}

fn parse_bits(raw: &str) -> Result<u32, Error> {
    if raw.len() != 8 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::InvalidSelection(
            "expected eight hexadecimal digits".into(),
        ));
    }
    Ok(u32::from_str_radix(raw, 16).unwrap())
}

pub fn new_esp(doc: &mut Document, args: &[String]) -> Result<Vec<String>, Error> {
    let (name, bytes) = match args {
        [name] => {
            let header = ck_masters::empty_esp::EmptyEsp {
                destination: name,
                internal_version: ck_fields::FALLOUT4_INTERNAL_VERSION,
                version_bits: 1f32.to_bits(),
                next_form_id: 0x800,
                masters: &[],
            };
            (
                name,
                header
                    .serialize(42)
                    .map_err(|e| Error::InvalidSelection(format!("new-esp header {e:?}")))?,
            )
        }
        [name, edid, raw] => {
            let seed =
                ck_fields::build_single_glob_esp(name, edid, f32::from_bits(parse_bits(raw)?), 362)
                    .map_err(|e| Error::InvalidSelection(format!("new-esp seed {e:?}")))?;
            (name, seed.bytes)
        }
        _ => {
            return Err(Error::InvalidSelection(
                "usage: new-esp <name.esp> [<edid> <8hex>]".into(),
            ))
        }
    };
    let len = bytes.len();
    let report = doc.open(
        OpenRequest::new(vec![PluginInput::from_memory(name, bytes, true)]),
        CancelControl::none(),
    )?;
    Ok(vec![format!("cmd=new-esp status=ok generation={} edit_sequence=0 active={name:?} bytes={len} forms={} source=memory",report.generation,report.form_count)])
}

pub fn create(doc: &mut Document, args: &[String]) -> Result<Vec<String>, Error> {
    let [rev, edid, raw] = args else {
        return Err(Error::InvalidSelection(
            "usage: create-glob <gen>:<seq> <edid> <8hex>".into(),
        ));
    };
    let revision = parse_revision(doc, rev)?;
    doc.check_revision(&revision)?;
    let bits = parse_bits(raw)?;
    let form = doc.create_glob(&revision, edid, f32::from_bits(bits))?;
    let current = doc.revision();
    let selection = doc.resolve_selection_by_handle(&current, form)?;
    Ok(vec![format!("cmd=create-glob status=ok generation={} edit_sequence={} form={}:{:06X} edid={edid:?} effective_bits={bits:08X} dirty=true changes=1",current.generation(),current.edit_sequence(),selection.namespace(),selection.local_id())])
}

pub fn validate(doc: &Document, args: &[String]) -> Result<Vec<String>, Error> {
    let [rev, spec, edid, raw] = args else {
        return Err(Error::InvalidSelection(
            "usage: validate-glob <gen>:<seq> <ns>:<hex> <edid> <8hex>".into(),
        ));
    };
    let revision = parse_revision(doc, rev)?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(spec)?;
    let expected = parse_bits(raw)?;
    let invalid = |reason: &str| Error::InvalidSelection(format!("validate-glob {reason}"));
    if !(1..=ck_fields::MAX_GLOB_EDID_LEN).contains(&edid.len())
        || !edid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(invalid("invalid EDID"));
    }
    if !f32::from_bits(expected).is_finite() {
        return Err(invalid("nonfinite FLTV"));
    }
    let view = doc.view().ok_or(Error::NoDocument)?;
    let registry = view.registry();
    let [plugin] = registry.plugins() else {
        return Err(invalid("expected standalone ESP"));
    };
    let [root] = plugin.root_groups.as_slice() else {
        return Err(invalid("expected one root group"));
    };
    let group = registry
        .group(*root)
        .map_err(|_| invalid("invalid group"))?;
    let count = plugin.versions.len();
    if plugin.source_identity.byte_len() > 16 << 20
        || !(1..=65536).contains(&count)
        || !plugin
            .tes4
            .as_ref()
            .is_some_and(|t| t.header.internal_version == 131 && t.header.form_id == 0)
        || plugin.hedr.version_bits != 1f32.to_bits()
        || plugin.hedr.num_records != 1 + count as u32
        || plugin.hedr.next_form_id != 0x800 + count as u32
        || !plugin.unkeyed_records.is_empty()
        || plugin.all_groups.len() != 1
        || group.header.group_type_raw != 0
        || group.header.label != *b"GLOB"
        || group.children.len() != count
        || plugin.versions.iter().enumerate().any(|(i, h)| {
            !registry.version(*h).is_ok_and(|v| {
                v.parent_group == Some(*root)
                    && v.record_type().0 == *b"GLOB"
                    && v.raw_form_id() == 0x800 + i as u32
            })
        })
    {
        return Err(invalid("unexpected GLOB layout or HEDR"));
    }
    let info = doc.inspect_typed_by_key(&revision, ns, id)?;
    let bits = doc.projected_glob_fltv(&revision, info.handle)?;
    let TypedInspectionPayload::GlobV131 { fields, .. } = info.payload else {
        return Err(invalid("expected GLOB v131"));
    };
    if info.winner_raw_form_id != Some(id)
        || !fields
            .edid
            .is_some_and(|e| e.raw_bytes().strip_suffix(&[0]) == Some(edid.as_bytes()))
    {
        return Err(invalid("FormID or EDID mismatch"));
    }
    if bits != expected {
        return Err(invalid("effective FLTV mismatch"));
    }
    Ok(vec![format!("cmd=validate-glob status=ok generation={} edit_sequence={} form={}:{id:06X} edid={edid:?} effective_bits={bits:08X} groups=1 hedr_count={} next_form_id={:08X} coverage=target",revision.generation(),revision.edit_sequence(),info.namespace.as_str(),plugin.hedr.num_records,plugin.hedr.next_form_id)])
}

pub fn copy(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = &tokens[0];
    let (args, cancel) = match &tokens[1..] {
        [args @ .., flag] if flag == "cancel=Publish" => {
            (args, CancelControl::at_phase(ck_document::Phase::Publish))
        }
        args => (args, CancelControl::none()),
    };
    if args.len() != 2 + usize::from(action == "duplicate-glob") {
        return Err(Error::InvalidSelection(
            "expected revision owner:local and EDID only for duplicate".into(),
        ));
    }
    let revision = parse_revision(doc, &args[0])?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(&args[1])?;
    let from = doc.resolve_selection_by_key(&revision, ns, id)?.handle();
    let result = if action == "duplicate-glob" {
        doc.duplicate_glob(&revision, from, &args[2], cancel)?
    } else {
        doc.override_glob(&revision, from, cancel)?
    };
    let current = doc.revision();
    let selection = doc.resolve_selection_by_handle(&current, result.form)?;
    Ok(vec![format!("cmd={action} status=ok generation={} edit_sequence={} form={}:{:06X} raw={:08X} published={:08X} effective_bits={:08X}",current.generation(),current.edit_sequence(),selection.namespace(),selection.local_id(),result.raw_form_id,result.published_form_id,result.bits)])
}

pub fn rename(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let (args, cancel) = match &tokens[1..] {
        [args @ .., flag] if flag == "cancel=Publish" => {
            (args, CancelControl::at_phase(ck_document::Phase::Publish))
        }
        args => (args, CancelControl::none()),
    };
    if tokens[0] == "set-glob-edid-pair" {
        let [rev, a, x, b, y] = args else {
            return Err(Error::InvalidSelection(
                "expected revision and two owner:hex EDID pairs".into(),
            ));
        };
        let revision = parse_revision(doc, rev)?;
        doc.check_revision(&revision)?;
        let resolve = |spec: &str| {
            let (ns, id) = parse_form_spec(spec)?;
            Ok::<_, Error>(doc.resolve_selection_by_key(&revision, ns, id)?.handle())
        };
        let rows =
            doc.set_glob_edid_pair(&revision, [(resolve(a)?, x), (resolve(b)?, y)], cancel)?;
        let current = doc.revision();
        return rows.into_iter().zip([x,y]).map(|(row,name)|{
            let selection=doc.resolve_selection_by_handle(&current,row.form)?;
            Ok(format!("cmd=set-glob-edid-pair status=ok generation={} edit_sequence={} form={}:{:06X} raw={:08X} published={:08X} effective_bits={:08X} edid={name:?} changed={}",current.generation(),current.edit_sequence(),selection.namespace(),selection.local_id(),row.raw_form_id,row.published_form_id,row.bits,row.changed))
        }).collect();
    }
    let [rev, spec, name] = args else {
        return Err(Error::InvalidSelection(format!(
            "usage: {} <gen>:<seq> <owner>:<hex> <edid> [cancel=Publish]",
            tokens[0]
        )));
    };
    let revision = parse_revision(doc, rev)?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(spec)?;
    let form = doc.resolve_selection_by_key(&revision, ns, id)?.handle();
    if tokens[0] == "set-edid" {
        let result = doc.set_edid(&revision, form, name, cancel)?;
        let current = doc.revision();
        let selection = doc.resolve_selection_by_handle(&current, result.form)?;
        let kind = if result.record_type == ck_fields::FOURCC_KYWD {
            "KYWD"
        } else if result.record_type == ck_fields::FOURCC_MISC {
            "MISC"
        } else {
            "GLOB"
        };
        return Ok(vec![format!("cmd=set-edid status=ok generation={} edit_sequence={} type={kind} form={}:{:06X} raw={:08X} published={:08X} edid={name:?} changed={}",current.generation(),current.edit_sequence(),selection.namespace(),selection.local_id(),result.raw_form_id,result.published_form_id,result.changed)]);
    }
    let result = doc.set_glob_edid(&revision, form, name, cancel)?;
    let current = doc.revision();
    let selection = doc.resolve_selection_by_handle(&current, result.form)?;
    Ok(vec![format!("cmd=set-glob-edid status=ok generation={} edit_sequence={} form={}:{:06X} raw={:08X} published={:08X} effective_bits={:08X} edid={name:?} changed={}",current.generation(),current.edit_sequence(),selection.namespace(),selection.local_id(),result.raw_form_id,result.published_form_id,result.bits,result.changed)])
}

pub fn misc_value(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let (args, cancel) = match &tokens[1..] {
        [args @ .., flag] if flag == "cancel=Publish" => {
            (args, CancelControl::at_phase(ck_document::Phase::Publish))
        }
        args => (args, CancelControl::none()),
    };
    let [rev, spec, input] = args else {
        return Err(Error::InvalidSelection(
            "expected revision owner:hex value [cancel=Publish]".into(),
        ));
    };
    let revision = parse_revision(doc, rev)?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(spec)?;
    let form = doc.resolve_selection_by_key(&revision, ns, id)?.handle();
    let value = input
        .parse::<i32>()
        .ok()
        .filter(|_| input.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| {
            Error::InvalidSelection("expected decimal MISC value 0..2147483647".into())
        })?;
    let result = doc.set_misc_value(&revision, form, value, cancel)?;
    let current = doc.revision();
    let selection = doc.resolve_selection_by_handle(&current, result.form)?;
    Ok(vec![format!("cmd=set-misc-value status=ok generation={} edit_sequence={} type=MISC form={}:{:06X} raw={:08X} published={:08X} value={} changed={}",current.generation(),current.edit_sequence(),selection.namespace(),selection.local_id(),result.raw_form_id,result.published_form_id,result.value,result.changed)])
}
