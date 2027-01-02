use crate::{catalog_cli::parse_form_spec, document_cli::parse_revision};
use ck_document::{Document, Error, ScalarValue, TypedScalarField};

fn parse_value(kind: &str, text: &str) -> Result<ScalarValue, Error> {
    let invalid =
        || Error::InvalidSelection("expected finite f32, i32, u32 or rgb R,G,B in range".into());
    match kind {
        "f32" => text
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
            .map(ScalarValue::Float)
            .ok_or_else(invalid),
        "i32" => text.parse().map(ScalarValue::Signed).map_err(|_| invalid()),
        "u32" => text
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| text.parse().ok())
            .flatten()
            .map(ScalarValue::Unsigned)
            .ok_or_else(invalid),
        "rgb" => {
            let mut parts = text.split(',');
            let mut rgb = [0; 3];
            for byte in &mut rgb {
                let part = parts.next().ok_or_else(invalid)?;
                if !part.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(invalid());
                }
                *byte = part.parse().map_err(|_| invalid())?;
            }
            if parts.next().is_some() {
                return Err(invalid());
            }
            Ok(ScalarValue::Rgb(rgb))
        }
        _ => Err(invalid()),
    }
}

pub fn dispatch(doc: &mut Document, tokens: &[String]) -> Result<Vec<String>, Error> {
    let action = &tokens[0];
    let set = action == "set-scalar";
    if tokens.len() != if set { 6 } else { 4 } {
        return Err(Error::InvalidSelection("usage: scalar <gen>:<seq> <ns>:<hex> FLTV|DATA|CNAM|TNAM or set-scalar with additional <f32|i32|u32|rgb> <value>".into()));
    }
    let revision = parse_revision(doc, &tokens[1])?;
    doc.check_revision(&revision)?;
    let (ns, id) = parse_form_spec(&tokens[2])?;
    let selection = doc.resolve_selection_by_key(&revision, ns, id)?;
    let form = selection.handle();
    let tag = &tokens[3];
    let field = match tag.as_str() {
        "FLTV" => TypedScalarField::GlobFltv,
        "DATA" => TypedScalarField::GmstData,
        "CNAM" => TypedScalarField::KywdCnam,
        "TNAM" => TypedScalarField::KywdTnam,
        _ => return Err(Error::InvalidSelection("unsupported scalar field".into())),
    };
    if set {
        doc.set_typed_scalar(&revision, form, field, parse_value(&tokens[4], &tokens[5])?)?;
    }
    let scalar = doc.projected_typed_scalar(&doc.revision(), form, field)?;
    let (kind, value) = match scalar.value {
        Some(ScalarValue::Float(n)) => ("f32", n.to_string()),
        Some(ScalarValue::Signed(n)) => ("i32", n.to_string()),
        Some(ScalarValue::Unsigned(n)) => ("u32", n.to_string()),
        Some(ScalarValue::Rgb([r, g, b])) => ("rgb", format!("{r},{g},{b}")),
        None => ("f32", "unavailable reason=nonfinite".into()),
    };
    let s = doc.status();
    Ok(vec![format!(
        "cmd={action} status=ok generation={} edit_sequence={} form={}:{id:06X} field={tag} kind={kind} value={value} bits={:08X} dirty={} changes={} undo_depth={} redo_depth={}",
        s.generation,s.edit_sequence,selection.namespace(),scalar.bits,s.is_dirty,s.change_count,s.undo_depth,s.redo_depth
    )])
}
