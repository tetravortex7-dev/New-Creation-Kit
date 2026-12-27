use super::*;

pub fn validate_with_workers<'g, 'r>(
    graph: &'g LinkGraph<'r>,
    init: &[InitRow],
    usage: Option<&Usage>,
    workers: usize,
) -> Result<Validation<'g, 'r>, Error> {
    if workers < 2 || graph.registry().forms_in_canonical_key_order().len() < 16384 {
        return validate(graph, init, usage);
    }
    validate_pair(graph, init, usage)
}

pub(super) fn validate_pair<'g, 'r>(
    graph: &'g LinkGraph<'r>,
    init: &[InitRow],
    usage: Option<&Usage>,
) -> Result<Validation<'g, 'r>, Error> {
    let order = graph.registry().forms_in_canonical_key_order();
    if init.len() > order.len() {
        return Err(Error::ExtraInitRows);
    }
    if order.len() < 2 {
        return validate(graph, init, usage);
    }
    let mid = order.len() / 2;
    let first = order[0];
    if init.first().is_some_and(|r| r.form != first) {
        return Err(Error::InitOrder { at: 0 });
    }
    let seed = graph.row(first)?.winner;
    let mut forms = Vec::with_capacity(order.len());
    forms.resize_with(order.len(), || FormReport {
        form: first,
        winner: seed,
        scope: Scope::Blocked,
        diagnostics: Vec::new(),
        usage: UsageEvidence::NotSupplied,
    });
    let fill = |start: usize, chunk: &[FormHandle], dst: &mut [FormReport]| {
        let mut groups = Vec::new();
        for (j, (&form, slot)) in chunk.iter().zip(dst).enumerate() {
            *slot = inspect_index(graph, init, usage, start + j, form, &mut groups)?;
        }
        Ok::<_, Error>(groups)
    };
    let merged = std::thread::scope(|scope| {
        let (left, right) = forms.split_at_mut(mid);
        let child =
            std::thread::Builder::new().spawn_scoped(scope, || fill(mid, &order[mid..], right));
        let Ok(child) = child else { return None };
        let left = fill(0, &order[..mid], left);
        let right = child
            .join()
            .unwrap_or_else(|p| std::panic::resume_unwind(p));
        Some(left.and_then(|mut left| {
            left.extend(right?);
            Ok(left)
        }))
    });
    let Some(groups) = merged else {
        drop(forms);
        return validate(graph, init, usage);
    };
    Ok(Validation {
        catalog_is_partial: graph.catalog_is_partial(),
        init_is_complete: init.len() == order.len(),
        forms,
        repair: RepairPlan {
            graph,
            groups: groups?,
            init_len: init.len(),
        },
    })
}
