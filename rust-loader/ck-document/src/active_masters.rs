use crate::{Document, DocumentRevision, Error, PluginSummary, UnsupportedFeature};
use ck_fields::{FieldEntryOwned, FieldValueOwned, RecordBodyOwned};
use ck_masters::{PluginExtension, PluginSlotClass};

#[derive(Debug, PartialEq, Eq)]
pub struct ActiveMasterList<'a> {
    pub selected: &'a [PluginSummary],
    pub active: Option<&'a PluginSummary>,
    pub declared_masters: Vec<&'a str>,
}

impl Document {
    pub fn active_master_list(
        &self,
        revision: &DocumentRevision,
    ) -> Result<ActiveMasterList<'_>, Error> {
        self.check_open_revision(revision)?;
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let registry = state.view.registry();
        let selected = state.plugins.as_slice();
        let mut result = ActiveMasterList {
            selected,
            active: None,
            declared_masters: Vec::new(),
        };
        let Some(idx) = registry.active_plugin_idx() else {
            return Ok(result);
        };
        let unavailable = || Error::InvalidQuery("active TES4 master metadata unavailable".into());
        let record = registry.plugin(idx).ok_or_else(unavailable)?;
        if record.key.extension() != PluginExtension::Esp
            || record.role.slot_class != PluginSlotClass::Regular
            || record.role.is_effective_master
            || record.header_flags.is_esl()
            || record.header_flags.unknown_bits() != 0
        {
            return Err(Error::Unsupported(UnsupportedFeature::ActiveMasterListRole));
        }
        let fields = record
            .tes4
            .as_ref()
            .and_then(|tes4| tes4.retained_fields.as_ref())
            .ok_or_else(unavailable)?;
        let RecordBodyOwned::Parsed { entries, .. } = &fields.body else {
            return Err(unavailable());
        };
        result.active = Some(selected.get(record.plan_index).ok_or_else(unavailable)?);
        for field in entries {
            if field.framing().tag != ck_format::FOURCC_MAST {
                continue;
            }
            let FieldEntryOwned::Known {
                value: FieldValueOwned::MasterName(bytes),
                ..
            } = field
            else {
                return Err(unavailable());
            };
            let name = bytes.strip_suffix(&[0]).ok_or_else(unavailable)?;
            result
                .declared_masters
                .push(std::str::from_utf8(name).map_err(|_| unavailable())?);
        }
        Ok(result)
    }
}
