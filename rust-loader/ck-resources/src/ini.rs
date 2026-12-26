use ck_masters::{LoadOrderPlan, PluginKey};

use crate::types::{ConfigVersion, TexturePolicy};

pub const INI_NONE_SENTINEL: &str = "<NONE>";
pub const CKPE_PRIMARY_TEXTURE_ARCHIVE: &str = "CreationKit - Textures.ba2";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IniArchiveKeys {
    pub s_resource_archive_list: Option<String>,
    pub s_resource_archive_list2: Option<String>,
    pub s_resource_archive_memory_cache_list: Option<String>,
    pub s_resource_start_up_archive_list: Option<String>,
    pub s_resource_index_file_list: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IniArchiveConfig {
    pub config_version: ConfigVersion,
    pub base_ini: IniArchiveKeys,
    pub custom_ini: IniArchiveKeys,
}

impl IniArchiveConfig {
    pub fn new(
        config_version: ConfigVersion,
        base_ini: IniArchiveKeys,
        custom_ini: IniArchiveKeys,
    ) -> Self {
        Self {
            config_version,
            base_ini,
            custom_ini,
        }
    }

    pub fn effective_exclusion_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pairs = [
            (
                self.custom_ini.s_resource_archive_list.as_deref(),
                self.base_ini.s_resource_archive_list.as_deref(),
            ),
            (
                self.custom_ini.s_resource_archive_list2.as_deref(),
                self.base_ini.s_resource_archive_list2.as_deref(),
            ),
            (
                self.custom_ini
                    .s_resource_archive_memory_cache_list
                    .as_deref(),
                self.base_ini
                    .s_resource_archive_memory_cache_list
                    .as_deref(),
            ),
            (
                self.custom_ini.s_resource_start_up_archive_list.as_deref(),
                self.base_ini.s_resource_start_up_archive_list.as_deref(),
            ),
            (
                self.custom_ini.s_resource_index_file_list.as_deref(),
                self.base_ini.s_resource_index_file_list.as_deref(),
            ),
        ];

        for (custom, base) in pairs {
            let effective = match custom {
                Some(val) if val != INI_NONE_SENTINEL => val,
                _ => base.unwrap_or(""),
            };
            for token in effective.split(',') {
                let trimmed = token.trim();
                if !trimmed.is_empty() {
                    out.push(trimmed.to_string());
                }
            }
        }
        out
    }

    pub fn is_excluded_from_modded_auto_attach(&self, archive_file_name: &str) -> bool {
        self.effective_exclusion_names()
            .iter()
            .any(|name| name.eq_ignore_ascii_case(archive_file_name))
    }

    pub fn filter_available_archives(&self, discovered_ba2_names: &[String]) -> Vec<String> {
        let exclusions = self.effective_exclusion_names();
        let mut available: Vec<String> = discovered_ba2_names.to_vec();
        for excluded in &exclusions {
            if let Some(pos) = available
                .iter()
                .position(|candidate| candidate.eq_ignore_ascii_case(excluded))
            {
                available.remove(pos);
            }
        }
        available
    }
}

pub fn is_texture_archive_name(archive_name: &str) -> bool {
    let needle = b" - textures";
    let hay = archive_name.as_bytes();
    if hay.len() < needle.len() {
        return false;
    }
    for window in hay.windows(needle.len()) {
        if window.eq_ignore_ascii_case(needle) {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachmentPlanProvenance {
    CkpeModdedDiscoveryModelNonResolver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlannedArchiveKind {
    PluginMain,
    PluginTextures,
    PrimaryEditorTextures,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedArchiveAttachment {
    pub archive_name: String,
    pub kind: PlannedArchiveKind,
    pub plugin_key: Option<PluginKey>,
    pub skipped_by_texture_policy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveAttachmentPlan {
    pub provenance: AttachmentPlanProvenance,
    pub config_version: ConfigVersion,
    pub texture_policy: TexturePolicy,
    pub available_after_ini_exclusions: Vec<String>,
    pub planned_attachments: Vec<PlannedArchiveAttachment>,
}

pub fn plan_ckpe_archive_attachments(
    load_order: &LoadOrderPlan,
    discovered_ba2_names: &[String],
    ini_config: &IniArchiveConfig,
    texture_policy: TexturePolicy,
) -> ArchiveAttachmentPlan {
    let available = ini_config.filter_available_archives(discovered_ba2_names);
    let mut planned = Vec::new();

    for plugin in &load_order.ordered_plugins {
        let stem = plugin_stem_before_last_dot(plugin.key.raw_name());
        let main_candidate = format!("{} - Main.ba2", stem);
        if let Some(matched) = find_case_insensitive(&available, &main_candidate) {
            planned.push(PlannedArchiveAttachment {
                archive_name: matched.to_string(),
                kind: PlannedArchiveKind::PluginMain,
                plugin_key: Some(plugin.key.clone()),
                skipped_by_texture_policy: false,
            });
        }

        let tex_candidate = format!("{} - Textures.ba2", stem);
        if let Some(matched) = find_case_insensitive(&available, &tex_candidate) {
            let skipped = texture_policy.blocks_texture_archives();
            if !skipped {
                planned.push(PlannedArchiveAttachment {
                    archive_name: matched.to_string(),
                    kind: PlannedArchiveKind::PluginTextures,
                    plugin_key: Some(plugin.key.clone()),
                    skipped_by_texture_policy: false,
                });
            }
        }
    }

    if !texture_policy.blocks_texture_archives() {
        if let Some(primary) =
            find_case_insensitive(discovered_ba2_names, CKPE_PRIMARY_TEXTURE_ARCHIVE)
        {
            planned.push(PlannedArchiveAttachment {
                archive_name: primary.to_string(),
                kind: PlannedArchiveKind::PrimaryEditorTextures,
                plugin_key: None,
                skipped_by_texture_policy: false,
            });
        }
    }

    ArchiveAttachmentPlan {
        provenance: AttachmentPlanProvenance::CkpeModdedDiscoveryModelNonResolver,
        config_version: ini_config.config_version,
        texture_policy,
        available_after_ini_exclusions: available,
        planned_attachments: planned,
    }
}

fn plugin_stem_before_last_dot(file_name: &str) -> &str {
    match file_name.rfind('.') {
        Some(idx) => &file_name[..idx],
        None => file_name,
    }
}

fn find_case_insensitive<'a>(list: &'a [String], target: &str) -> Option<&'a str> {
    list.iter()
        .find(|item| item.eq_ignore_ascii_case(target))
        .map(String::as_str)
}
