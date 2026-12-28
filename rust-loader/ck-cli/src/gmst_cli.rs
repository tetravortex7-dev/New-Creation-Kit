use crate::{catalog_cli::parse_form_spec, document_cli::parse_revision};
use ck_document::{Document, Error, GmstData, GmstNumericKind, TypedInspectionPayload};

fn format_kind(kind: GmstNumericKind) -> &'static str {
    match kind {
        GmstNumericKind::Float => "float",
        GmstNumericKind::IntegerI => "integer_i",
        GmstNumericKind::IntegerU => "integer_u",
    }
}

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = tokens[0].as_str();
    let set = action == "set-gmst-data";
    if tokens.len() != 3 + usize::from(set) {
        return Err(Error::InvalidSelection(
            "usage: gmst-data <gen>:<seq> <ns>:<hex> or set-gmst-data <gen>:<seq> <ns>:<hex> <8hex>"
                .into(),
        ));
    }
    let revision = parse_revision(doc, &tokens[1])?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(&tokens[2])?;
    let selection = doc.resolve_selection_by_key(&revision, ns, id)?;
    let form = selection.handle();
    let (bits, kind, pending) = if set {
        let raw = &tokens[3];
        if raw.len() != 8 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::InvalidSelection(
                "expected eight hexadecimal digits".into(),
            ));
        }
        let bits = u32::from_str_radix(raw, 16).unwrap();
        let (_, kind) = doc.set_gmst_data(&revision, form, bits)?;
        let pending = doc.gmst_changes().iter().find(|c| c.form == form);
        (bits, format_kind(kind), pending)
    } else {
        let bits = doc.projected_gmst_data(&revision, form)?;
        let pending = doc.gmst_changes().iter().find(|c| c.form == form);
        let kind = if let Some(c) = pending {
            format_kind(c.kind)
        } else {
            match doc.inspect_typed_form(&revision, form)?.payload {
                TypedInspectionPayload::GmstV131 { fields, .. } => match fields.data {
                    Some(GmstData::Float(_)) => "float",
                    Some(GmstData::IntegerI(_)) => "integer_i",
                    Some(GmstData::IntegerU(_)) => "integer_u",
                    _ => return Err(ck_edit::Error::IncompleteSchema.into()),
                },
                _ => return Err(ck_edit::Error::IncompleteSchema.into()),
            }
        };
        (bits, kind, pending)
    };
    let original = pending.map_or(bits, |c| c.before);
    let status = doc.status();
    let line = format!(
        "cmd={action} status=ok generation={} edit_sequence={} form={}:{:06X} kind={kind} original_u32={original:08X} effective_u32={bits:08X} pending={} dirty={} changes={} changed_slots={} changed_globs={} changed_kywds={} changed_gmsts={} undo_depth={} redo_depth={}",
        status.generation,
        status.edit_sequence,
        selection.namespace(),
        selection.local_id(),
        pending.is_some(),
        status.is_dirty,
        status.change_count,
        doc.changes().len(),
        doc.glob_changes().len(),
        doc.kywd_changes().len(),
        doc.gmst_changes().len(),
        status.undo_depth,
        status.redo_depth,
    );
    Ok(vec![line])
}

pub fn lookup(doc: &Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    use crate::document_cli::parse_usize;
    use ck_document::VersionSelector;
    use ck_io::{FileSource, SourceGeneration};
    use ck_resources::{
        Ba2Archive, Ba2SupportPolicy, ConfigVersion, LanguageScope, LanguageTag, PathPolicyVersion,
        ResourceCatalog, ResourceError, ResourceLimits, TexturePolicy,
    };
    use std::fmt::Write;
    use std::path::Path;

    let [_, rev, form, index, lang, source, limit] = tokens else {
        return Err(Error::InvalidSelection(
            "usage: lookup-gmst-string <gen>:<seq> <ns>:<hex> <index> <language> <strings-or-ba2> <max_bytes>".into(),
        ));
    };
    let revision = parse_revision(doc, rev)?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(form)?;
    let selection = doc.resolve_selection_by_key(&revision, ns, id)?;
    let selector = VersionSelector::Index(parse_usize(index, "version index")?);
    let limit = parse_usize(limit, "max_bytes")?;
    let language = LanguageTag::parse(lang).map_err(ck_strings::Error::from)?;
    let policy = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;
    let mut catalog = ResourceCatalog::new(
        policy,
        language.clone(),
        ConfigVersion::new(1),
        TexturePolicy::AllowAll,
        ResourceLimits::default(),
    );
    let reg = doc.view().ok_or(Error::NoDocument)?.registry();
    catalog.apply_plugin_revisions(
        reg.plugins()
            .iter()
            .map(|p| (p.key.clone(), p.revision))
            .collect(),
    );
    let path = Path::new(source);
    let file = FileSource::open_autonomous(path, SourceGeneration::new(1))
        .map_err(ResourceError::from)
        .map_err(ck_strings::Error::from)?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("strings"))
    {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error::InvalidSelection("invalid table name".into()))?;
        let relative = ck_resources::ResourcePath::parse(&format!("Strings/{name}"), policy)
            .map_err(ck_strings::Error::Path)?;
        catalog.register_loose_source(relative, LanguageScope::Any, Box::new(file));
    } else {
        let archive = Ba2Archive::open(
            source.as_str(),
            Box::new(file),
            policy,
            Ba2SupportPolicy::GnrlV1AndV8,
            catalog.limits(),
            None,
        )
        .map_err(ck_strings::Error::from)?;
        catalog
            .try_attach_archive(archive, LanguageScope::Any, None)
            .map_err(ck_strings::Error::from)?;
    }
    let result =
        doc.lookup_gmst_string(&revision, &selection, selector, language, &catalog, limit)?;
    let mut line = format!(
        "cmd=lookup-gmst-string status=ok generation={} edit_sequence={} form={}:{:06X} version_index={} plugin={} source_revision={} record_seq={} language={} table=STRINGS raw_u32={:08X} id_status={:?} rows={}",
        revision.generation(), revision.edit_sequence(), selection.namespace(), selection.local_id(),
        result.version_index, result.request.plugin.canonical_name(), result.request.revision.0,
        result.record_seq, result.request.language.raw(), result.id, result.status, result.rows,
    );
    if let Some(bytes) = result.bytes {
        write!(line, " len={} raw_hex=", bytes.len()).unwrap();
        for byte in bytes {
            write!(line, "{byte:02X}").unwrap();
        }
    }
    Ok(vec![line])
}
