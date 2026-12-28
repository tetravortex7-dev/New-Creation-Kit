use crate::catalog::MAX_FILTER_INPUT_LEN;
use crate::command::Error;
use crate::read_model::{unknown_plugin_name, SharedName};
use crate::types::DocumentRevision;
use ck_keys::{FormNamespaceClass, LocalFormNumber, StableFormKey, REGULAR_LOCAL_MAX};
use ck_masters::parse_plugin_key;
use ck_session::View;
use ck_store::{FormHandle, FormRegistry, PluginIdx};

#[derive(Debug, Clone)]
pub struct FormSelection {
    revision: DocumentRevision,
    handle: FormHandle,
    canonical_row: usize,
    namespace: SharedName,
    namespace_class: FormNamespaceClass,
    local_id: u32,
}

impl FormSelection {
    pub fn revision(&self) -> &DocumentRevision {
        &self.revision
    }

    pub fn generation(&self) -> u64 {
        self.revision.generation()
    }

    pub fn edit_sequence(&self) -> u64 {
        self.revision.edit_sequence()
    }

    pub fn handle(&self) -> FormHandle {
        self.handle
    }

    pub fn canonical_row(&self) -> usize {
        self.canonical_row
    }

    pub fn namespace(&self) -> &str {
        self.namespace.as_str()
    }

    pub fn namespace_shared(&self) -> &SharedName {
        &self.namespace
    }

    pub fn namespace_class(&self) -> FormNamespaceClass {
        self.namespace_class
    }

    pub fn local_id(&self) -> u32 {
        self.local_id
    }
}

pub(crate) fn shared_plugin_name(plugin_names: &[SharedName], idx: PluginIdx) -> SharedName {
    plugin_names
        .get(idx.as_usize())
        .cloned()
        .unwrap_or_else(unknown_plugin_name)
}

pub(crate) fn lookup_handle_by_key(
    reg: &FormRegistry,
    namespace: &str,
    local_id: u32,
) -> Result<Option<(FormHandle, PluginIdx, StableFormKey)>, Error> {
    if namespace.is_empty() {
        return Err(Error::InvalidSelection("namespace cannot be empty".into()));
    }
    if local_id == 0 || local_id > REGULAR_LOCAL_MAX {
        return Err(Error::InvalidSelection(
            "local_id must be in 0x000001..=0xFFFFFF".into(),
        ));
    }
    let max_loaded_len = reg
        .plugins()
        .iter()
        .map(|p| p.key.raw_name().len())
        .max()
        .unwrap_or(0);
    if namespace.len() > max_loaded_len && namespace.len() > MAX_FILTER_INPUT_LEN {
        return Ok(None);
    }
    let plugin_key = parse_plugin_key(namespace.as_bytes(), reg.name_policy())
        .map_err(|e| Error::InvalidSelection(format!("invalid namespace {namespace:?}: {e}")))?;
    let Some(plugin) = reg.plugin_by_key(&plugin_key) else {
        return Ok(None);
    };
    let Ok(local) = LocalFormNumber::new(local_id, plugin.slot.class(), reg.key_profile()) else {
        return Ok(None);
    };
    let stable_key = StableFormKey::new(plugin.key.clone(), local);
    let Some(handle) = reg.form_handle_by_stable_key(&stable_key) else {
        return Ok(None);
    };
    Ok(Some((handle, plugin.idx, stable_key)))
}

pub(crate) fn canonical_row_for_key(view: &View, target_key: &StableFormKey) -> Option<usize> {
    let reg = view.registry();
    view.forms()
        .binary_search_by(|form| {
            let entry = reg.form(form.handle).expect("published view form handle");
            entry.stable_key.cmp(target_key)
        })
        .ok()
}

pub(crate) fn canonical_row_for_handle(view: &View, handle: FormHandle) -> Result<usize, Error> {
    let reg = view.registry();
    let entry = reg.form(handle).map_err(|_| Error::StaleHandle)?;
    let row = canonical_row_for_key(view, &entry.stable_key).ok_or(Error::StaleHandle)?;
    if view.forms().get(row).is_some_and(|f| f.handle == handle) {
        Ok(row)
    } else {
        Err(Error::StaleHandle)
    }
}

pub(crate) fn resolve_selection_by_key(
    view: &View,
    plugin_names: &[SharedName],
    revision: DocumentRevision,
    namespace: &str,
    local_id: u32,
) -> Result<FormSelection, Error> {
    let reg = view.registry();
    let (handle, plugin_idx, stable_key) =
        lookup_handle_by_key(reg, namespace, local_id)?.ok_or(Error::FormNotFound)?;
    let canonical_row = canonical_row_for_key(view, &stable_key).ok_or(Error::FormNotFound)?;
    if !view
        .forms()
        .get(canonical_row)
        .is_some_and(|f| f.handle == handle)
    {
        return Err(Error::FormNotFound);
    }
    let plugin = reg.plugin(plugin_idx).ok_or(Error::FormNotFound)?;
    Ok(FormSelection {
        revision,
        handle,
        canonical_row,
        namespace: shared_plugin_name(plugin_names, plugin_idx),
        namespace_class: plugin.slot.class(),
        local_id,
    })
}

pub(crate) fn resolve_selection_by_handle(
    view: &View,
    plugin_names: &[SharedName],
    revision: DocumentRevision,
    handle: FormHandle,
) -> Result<FormSelection, Error> {
    let reg = view.registry();
    let canonical_row = canonical_row_for_handle(view, handle)?;
    let entry = reg.form(handle).map_err(|_| Error::StaleHandle)?;
    Ok(FormSelection {
        revision,
        handle,
        canonical_row,
        namespace: shared_plugin_name(plugin_names, entry.namespace_idx),
        namespace_class: entry.target_class,
        local_id: entry.stable_key.local().raw(),
    })
}

pub(crate) fn validate_selection_in_view(
    view: &View,
    current_revision: &DocumentRevision,
    selection: &FormSelection,
) -> Result<usize, Error> {
    if !current_revision.matches(&selection.revision) {
        return Err(Error::StaleHandle);
    }
    let row = canonical_row_for_handle(view, selection.handle)?;
    if row != selection.canonical_row {
        return Err(Error::StaleHandle);
    }
    Ok(row)
}
