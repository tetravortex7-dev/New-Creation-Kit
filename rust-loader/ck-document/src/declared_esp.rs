use crate::{CancelControl, Document, DocumentRevision, Error, Phase, SaveAsRequest};
use ck_io::{ByteSource, MemorySource, SourceGeneration};
use ck_masters::{
    empty_esp::{EmptyEsp, Master},
    PluginExtension, PluginSlotClass, SourceRevision, DEFAULT_MAX_MASTERS_PER_PLUGIN,
};
use ck_session::{Progress, Session};
use ck_store::{PluginIngestState, PluginRecord};
use std::path::PathBuf;

#[derive(Debug)]
pub struct InitializedEsp {
    pub output: PathBuf,
    pub bytes: usize,
}

fn invalid(reason: &str) -> Error {
    Error::InvalidSelection(format!("init-esp {reason}"))
}

pub(crate) fn check_master(record: &PluginRecord) -> Result<(), Error> {
    let tes4 = record
        .tes4
        .as_ref()
        .ok_or_else(|| invalid("missing TES4"))?;
    if record.key.extension() != PluginExtension::Esm
        || record.role.slot_class != PluginSlotClass::Regular
        || !record.role.is_effective_master
        || record.role.is_active
        || record.file_localized
        || record.header_flags.raw != 1
        || record.ingest_state != PluginIngestState::Completed
        || tes4.header.flags != record.header_flags.raw
        || tes4.header.internal_version != 131
        || tes4.header.form_id != 0
        || tes4.hedr != Some(record.hedr)
        || tes4.retained_fields.is_none()
        || ![0.95f32.to_bits(), 1f32.to_bits()].contains(&record.hedr.version_bits)
    {
        return Err(invalid("unsupported master"));
    }
    Ok(())
}

impl Document {
    pub fn initialize_esp(
        &self,
        revision: &DocumentRevision,
        destination: &str,
        masters: &[&str],
        output: &SaveAsRequest,
        cancel: CancelControl,
    ) -> Result<InitializedEsp, Error> {
        self.check_open_revision(revision)?;
        if self.is_dirty() {
            return Err(Error::UnsavedChanges);
        }
        let state = self.state.as_ref().ok_or(Error::NoDocument)?;
        let registry = state.view.registry();
        if registry.active_plugin_idx().is_some() || state.has_usage {
            return Err(invalid("requires read-only selection"));
        }
        if masters.is_empty() || masters.len() > DEFAULT_MAX_MASTERS_PER_PLUGIN {
            return Err(invalid("master count"));
        }
        let declarations: Vec<_> = masters
            .iter()
            .map(|name| Master { name, data: 0 })
            .collect();
        let limit = output
            .byte_limit
            .unwrap_or(self.config.save_byte_limit)
            .min(self.config.save_byte_limit);
        let bytes = EmptyEsp {
            destination,
            internal_version: ck_fields::FALLOUT4_INTERNAL_VERSION,
            version_bits: 1f32.to_bits(),
            next_form_id: 0x800,
            masters: &declarations,
        }
        .serialize(limit)
        .map_err(|e| invalid(&format!("header {e:?}")))?;
        if registry
            .plugins()
            .iter()
            .any(|p| p.key.raw_name().eq_ignore_ascii_case(destination))
        {
            return Err(invalid("destination already selected"));
        }
        let mut inputs = Vec::with_capacity(masters.len() + 1);
        let mut previous = None;
        let mut remaining = self.config.source_budget;
        for &name in masters {
            let record = registry
                .plugins()
                .iter()
                .find(|p| p.key.raw_name() == name)
                .ok_or_else(|| invalid("missing exact master"))?;
            if previous.is_some_and(|index| index >= record.plan_index) {
                return Err(invalid("master order"));
            }
            previous = Some(record.plan_index);
            check_master(record)?;
            let pin = state
                .pinned
                .iter()
                .find(|p| p.name == name)
                .ok_or(ck_save::Error::Binding)?;
            if pin.active
                || record.revision != Some(pin.revision)
                || pin.source.identity() != &record.source_identity
                || pin
                    .path
                    .as_ref()
                    .is_some_and(|path| path.file_name().and_then(|s| s.to_str()) != Some(name))
            {
                return Err(ck_save::Error::Binding.into());
            }
            remaining = remaining
                .checked_sub(pin.source.len())
                .ok_or(ck_save::Error::Budget)?;
            inputs.push(pin.as_save_input());
        }
        if bytes.len() as u64 > remaining {
            return Err(ck_save::Error::Budget.into());
        }
        state.verify_files()?;
        let source =
            MemorySource::from_vec(bytes, SourceGeneration::new(self.next_source_generation));
        inputs.push(ck_save::Input {
            name: destination.as_bytes(),
            revision: SourceRevision(self.next_source_revision),
            active: true,
            source: &source,
        });
        let plugins: Vec<_> = inputs.iter().map(ck_save::Input::plugin).collect();
        let budget = self.config.save_verifier_session_budget();
        let mut session = Session::new(1, budget).with_stage_limits(self.config.stage_limits);
        let mut diagnostics = crate::CandidateDiagnostics::default();
        let result = session.load_observed(&plugins, None, None, |event| {
            if let Progress::Begin(phase) = event {
                diagnostics.phases_started.push(phase);
                if cancel.should_cancel(phase) {
                    diagnostics.cancelled_at = Some(phase);
                    return false;
                }
            }
            true
        });
        let view = result.map_err(|e| match diagnostics.cancelled_at {
            Some(phase) => Error::Cancelled { phase, diagnostics },
            None => Error::OpenFailed {
                phase: e.phase,
                detail: e.detail,
                diagnostics,
            },
        })?;
        let plan = ck_edit::plan_own_form(&view, &plugins).map_err(Error::OwnForm)?;
        if plan.key.namespace().raw_name() != destination
            || plan.cursor != 0x800
            || plan.raw_form_id != ((masters.len() as u32) << 24 | 0x800)
        {
            return Err(ck_save::Error::Mismatch.into());
        }
        let editor = ck_edit::Editor::new(&mut session, 0)?;
        let mut verification = Ok(());
        let result = ck_save::save_copy_checked(
            &editor,
            &inputs,
            &output.workspace,
            &output.directory,
            limit,
            budget,
            || {
                verification = state.verify_files();
                verification.is_ok() && !cancel.should_cancel(Phase::Publish)
            },
        );
        verification?;
        let report = result?;
        Ok(InitializedEsp {
            output: report.output,
            bytes: report.bytes,
        })
    }
}
