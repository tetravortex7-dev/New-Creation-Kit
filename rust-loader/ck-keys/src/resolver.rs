use crate::error::KeyError;
use crate::session::{KeySession, PluginNamespace};
use crate::types::{
    RawFormContext, RawFormId, RawFormRole, RawResolution, SessionFormKey, StableFormKey,
};

#[derive(Debug, Clone, Copy)]
pub struct PluginKeyResolver<'a> {
    pub(crate) session: &'a KeySession,
    pub(crate) plugin_index: usize,
}

impl<'a> PluginKeyResolver<'a> {
    pub const fn session(&self) -> &'a KeySession {
        self.session
    }

    pub fn stable_to_session(
        &self,
        stable_key: &StableFormKey,
    ) -> Result<SessionFormKey, KeyError> {
        self.session.stable_to_session(stable_key)
    }

    pub fn plugin(&self) -> &'a PluginNamespace {
        self.session.plugin_unchecked(self.plugin_index)
    }

    pub fn make_raw_id(&self, raw: u32, context: RawFormContext) -> RawFormId {
        let plugin = self.plugin();
        RawFormId::new(
            raw,
            plugin.key.clone(),
            plugin.revision,
            plugin.mast_version.clone(),
            context,
        )
    }

    pub fn resolve_u32(
        &self,
        raw: u32,
        context: RawFormContext,
    ) -> Result<RawResolution, KeyError> {
        let raw_id = self.make_raw_id(raw, context);
        self.session
            .resolve_in_plugin_index(self.plugin_index, raw_id)
    }

    pub fn resolve_raw(&self, raw_id: &RawFormId) -> Result<RawResolution, KeyError> {
        self.session
            .validate_raw_context_for_plugin(self.plugin_index, raw_id)?;
        self.session
            .resolve_in_plugin_index(self.plugin_index, raw_id.clone())
    }

    pub fn encode_stable(
        &self,
        stable_key: &StableFormKey,
        context: RawFormContext,
    ) -> Result<RawFormId, KeyError> {
        if !matches!(
            context.role,
            RawFormRole::RecordDefinition | RawFormRole::FieldReference
        ) {
            return Err(KeyError::InvalidEncodeContext { role: context.role });
        }
        let source = self.plugin();
        if stable_key.namespace().policy() != self.session.name_policy() {
            return Err(KeyError::PolicyMismatch {
                session_policy: self.session.name_policy(),
                requested_policy: stable_key.namespace().policy(),
            });
        }

        let target_idx = self.session.lookup_plugin_index(stable_key.namespace())?;
        let target = self.session.plugin_unchecked(target_idx);
        self.session
            .require_valid_local(stable_key.local().raw(), target)?;

        let high_byte: u8 = if target_idx == self.plugin_index {
            source.master_count() as u8
        } else {
            let Some(mast_pos) = source
                .master_plan_indices()
                .iter()
                .position(|&idx| idx == target_idx)
            else {
                return Err(KeyError::TargetPluginNotInMasterTable {
                    source_plugin: source.key.clone(),
                    target_plugin: target.key.clone(),
                });
            };
            mast_pos as u8
        };

        let raw = ((high_byte as u32) << 24) | stable_key.local().raw();
        if raw == 0 {
            return Err(KeyError::NullEncodedFormId);
        }
        Ok(self.make_raw_id(raw, context))
    }
}
