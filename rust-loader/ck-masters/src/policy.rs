use crate::identity::NamePolicyVersion;

pub const DEFAULT_MAX_REGULAR_PLUGINS: usize = 254;
pub const DEFAULT_MAX_LIGHT_PLUGINS: usize = 4096;
pub const DEFAULT_MAX_MASTERS_PER_PLUGIN: usize = 253;

pub const FALLOUT4_BASE_MASTERS: [&str; 7] = [
    "Fallout4.esm",
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotLimits {
    pub max_regular_plugins: usize,
    pub max_light_plugins: usize,
    pub max_masters_per_plugin: usize,
}

impl SlotLimits {
    pub const fn fallout4_default() -> Self {
        Self {
            max_regular_plugins: DEFAULT_MAX_REGULAR_PLUGINS,
            max_light_plugins: DEFAULT_MAX_LIGHT_PLUGINS,
            max_masters_per_plugin: DEFAULT_MAX_MASTERS_PER_PLUGIN,
        }
    }
}

impl Default for SlotLimits {
    fn default() -> Self {
        Self::fallout4_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImplicitDependencyPolicy {
    ResolveFromCatalog,
    RequireExplicitSelection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MastNulPolicy {
    RequireSingleTrailingNul,
    AllowOptionalTrailingNul,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterPolicy {
    pub name_policy: NamePolicyVersion,
    pub mast_nul_policy: MastNulPolicy,
    pub implicit_dependencies: ImplicitDependencyPolicy,
    pub allow_save_esm: bool,
    pub allow_master_esp: bool,
    pub allow_active_with_dependents: bool,
    pub slot_limits: SlotLimits,
    pub base_masters: Vec<String>,
}

impl MasterPolicy {
    pub fn fallout4_default() -> Self {
        Self {
            name_policy: NamePolicyVersion::AsciiCaseInsensitiveV1,
            mast_nul_policy: MastNulPolicy::RequireSingleTrailingNul,
            implicit_dependencies: ImplicitDependencyPolicy::ResolveFromCatalog,
            allow_save_esm: false,
            allow_master_esp: false,
            allow_active_with_dependents: false,
            slot_limits: SlotLimits::fallout4_default(),
            base_masters: FALLOUT4_BASE_MASTERS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        }
    }

    pub fn with_name_policy(mut self, name_policy: NamePolicyVersion) -> Self {
        self.name_policy = name_policy;
        self
    }

    pub fn with_mast_nul_policy(mut self, mast_nul_policy: MastNulPolicy) -> Self {
        self.mast_nul_policy = mast_nul_policy;
        self
    }

    pub fn with_implicit_dependencies(
        mut self,
        implicit_dependencies: ImplicitDependencyPolicy,
    ) -> Self {
        self.implicit_dependencies = implicit_dependencies;
        self
    }

    pub fn with_allow_save_esm(mut self, allow_save_esm: bool) -> Self {
        self.allow_save_esm = allow_save_esm;
        self
    }

    pub fn with_allow_master_esp(mut self, allow_master_esp: bool) -> Self {
        self.allow_master_esp = allow_master_esp;
        self
    }

    pub fn with_allow_active_with_dependents(mut self, allow: bool) -> Self {
        self.allow_active_with_dependents = allow;
        self
    }

    pub fn with_slot_limits(mut self, slot_limits: SlotLimits) -> Self {
        self.slot_limits = slot_limits;
        self
    }

    pub fn with_base_masters<I, S>(mut self, base_masters: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.base_masters = base_masters.into_iter().map(Into::into).collect();
        self
    }
}

impl Default for MasterPolicy {
    fn default() -> Self {
        Self::fallout4_default()
    }
}
