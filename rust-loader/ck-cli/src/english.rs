use ck_fields::{inspect_plugin_source, LocalizedTableKind as Kind};
use ck_format::Limits;
use ck_io::{FileSource, SourceGeneration};
use ck_masters::{
    resolve_standalone, MasterPolicy, NamePolicyVersion, PluginCatalog, PluginSelection,
    SelectionEntry,
};
use ck_resources::{
    Ba2Archive, Ba2SupportPolicy, ConfigVersion, LanguageScope, LanguageTag, PathPolicyVersion,
    ResourceCatalog, ResourceLimits, TexturePolicy,
};
use ck_session::{Plugin, Tables};
use ck_strings::TableRequest;
use std::path::Path;

pub struct English {
    catalog: ResourceCatalog,
    requests: Vec<TableRequest>,
}

impl English {
    pub fn open(dir: &Path, plugins: &[Plugin<'_>]) -> Result<Self, String> {
        let mut candidates = Vec::new();
        let mut selected = Vec::new();
        for p in plugins {
            let snapshot =
                inspect_plugin_source(p.source, p.name, p.revision, Limits::load_lab_default())
                    .map_err(|e| {
                        format!(
                            "phase=Sources file={} reason={e:?}",
                            String::from_utf8_lossy(p.name)
                        )
                    })?;
            candidates.push(snapshot.to_catalog_candidate());
            selected.push(SelectionEntry::selected(p.name));
        }
        let manifest = PluginCatalog::build(candidates, NamePolicyVersion::AsciiCaseInsensitiveV1)
            .map_err(|e| format!("phase=Masters reason={e:?}"))?;
        let plan = resolve_standalone(
            &manifest,
            &PluginSelection::new(selected),
            &MasterPolicy::default(),
        )
        .map_err(|e| format!("phase=Masters reason={e:?}"))?;
        let policy = PathPolicyVersion::AsciiCaseInsensitiveBackslashV1;
        let language =
            LanguageTag::parse("en").map_err(|e| format!("phase=Resources reason={e:?}"))?;
        let mut catalog = ResourceCatalog::new(
            policy,
            language.clone(),
            ConfigVersion::new(1),
            TexturePolicy::AllowAll,
            ResourceLimits::default(),
        );
        catalog.apply_load_order_plan(&plan);
        let mut requests = Vec::new();
        for p in &plan.ordered_plugins {
            if !p.header_flags.is_localized() {
                continue;
            }
            let name = match p.key.canonical_name() {
                "fallout4.esm" => "Fallout4 - Interface.ba2",
                "dlccoast.esm" => "DLCCoast - Main.ba2",
                "dlcnukaworld.esm" => "DLCNukaWorld - Main.ba2",
                other => {
                    return Err(format!(
                        "phase=Resources unsupported_localized_plugin={other:?}"
                    ))
                }
            };
            let path = dir.join(name);
            let source = FileSource::open_autonomous(&path, SourceGeneration::new(1))
                .map_err(|e| format!("phase=Resources file={path:?} reason={e:?}"))?;
            let archive = Ba2Archive::open(
                name,
                Box::new(source),
                policy,
                Ba2SupportPolicy::GnrlV1AndV8,
                catalog.limits(),
                None,
            )
            .map_err(|e| format!("phase=Resources file={path:?} reason={e:?}"))?;
            catalog
                .try_attach_archive(archive, LanguageScope::Any, Some(p.key.clone()))
                .map_err(|e| format!("phase=Resources file={path:?} reason={e:?}"))?;
            println!(
                "phase=Catalog archive={name:?} plugin={} language=en",
                p.key.canonical_name()
            );
            for kind in [Kind::Strings, Kind::DlStrings, Kind::IlStrings] {
                requests.push(TableRequest {
                    plugin: p.key.clone(),
                    revision: p.revision.ok_or("phase=Resources missing revision")?,
                    language: language.clone(),
                    kind,
                });
            }
        }
        if requests.is_empty() {
            return Err("phase=Resources no localized plugins selected".into());
        }
        Ok(Self { catalog, requests })
    }

    pub fn tables(&self) -> Tables<'_> {
        Tables {
            catalog: &self.catalog,
            requests: &self.requests,
        }
    }
}
