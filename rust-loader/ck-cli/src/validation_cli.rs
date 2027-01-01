use crate::{
    catalog_cli::parse_form_spec,
    document_cli::{format_scope, parse_revision},
};
use ck_document::{Document, Error, ProjectionValidation, ValidationSource, ValidationTarget};

fn physical(source: Option<&ValidationSource>) -> String {
    source.map_or_else(
        || "none".into(),
        |s| {
            format!(
                "{:?}#{}/{}:{:08X}:{:?}:v{}",
                s.file,
                s.record_seq,
                s.header_offset,
                s.raw_id,
                s.kind.to_string(),
                s.internal_version
            )
        },
    )
}

fn target(t: &ValidationTarget) -> String {
    format!(
        "{:?}:{:06X} raw={:08X} physical={}",
        t.owner,
        t.local_id,
        t.raw,
        physical(t.physical.as_ref())
    )
}

pub(crate) fn run(doc: &Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let [cmd, rev, key] = tokens else {
        return Err(Error::InvalidSelection(
            "usage: diagnose|validate <gen>:<seq> <owner>:<local_hex>".into(),
        ));
    };
    let rev = parse_revision(doc, rev)?;
    doc.check_revision(&rev)?;
    let (owner, id) = parse_form_spec(key)?;
    let s = doc.resolve_selection_by_key(&rev, owner, id)?;
    let report = doc.validate_projection(&rev, &s)?;
    use ProjectionValidation::*;
    let result = match &report.current {
        CheckedLnam(rows) => format!("checked_lnam slots={}", rows.len()),
        NativeOnly => "unsupported_native_only".into(),
        Inactive => "inactive".into(),
        Blocked => "blocked".into(),
        LimitExceeded { fields, slots } => format!("limit_exceeded fields={fields} slots={slots}"),
        Inconsistent { slot } => format!("inconsistent slot={slot}"),
    };
    let summary=format!("cmd={cmd} revision={}:{} owner={:?} local={:06X} source={} loaded_scope={:?} current={result}",rev.generation(),rev.edit_sequence(),s.namespace(),s.local_id(),physical(report.source.as_ref()),format_scope(report.loaded_scope));
    let mut lines = vec![summary];
    if let CheckedLnam(rows) = report.current {
        for (slot, r) in rows.iter().enumerate() {
            lines.push(format!(
                "cmd=lnam slot={slot} loaded={} current={}",
                target(&r.loaded),
                target(&r.current)
            ))
        }
    } else if cmd == "validate" {
        return Err(Error::InvalidQuery(lines.remove(0)));
    }
    Ok(lines)
}

#[cfg(test)]
#[path = "../tests/support/c28.rs"]
mod c28;

#[test]
fn register_c28_checked_output() {
    use ck_document::{CancelControl, OpenRequest, PluginInput};
    let mut doc = Document::new(Default::default());
    let input = PluginInput::from_memory("Probe.esp", c28::IMAGE.to_vec(), true);
    doc.open(OpenRequest::new(vec![input]), CancelControl::none())
        .unwrap();
    let status = doc.status();
    for command in ["diagnose", "validate"] {
        let args = [command, "1:0", "Probe.esp:800"].map(String::from);
        let lines = run(&doc, &args).unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("current=checked_lnam slots=1"));
        assert!(lines[0].contains("owner=\"probe.esp\" local=000800"));
        assert!(lines[1].contains("loaded=\"probe.esp\":000800 raw=00000800"));
        assert!(lines[1].contains("current=\"probe.esp\":000800 raw=00000800"));
        assert_eq!(run(&doc, &args).unwrap(), lines);
    }
    assert_eq!(doc.status(), status);
}
