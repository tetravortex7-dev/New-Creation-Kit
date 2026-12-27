use crate::types::{
    DocumentConfig, DEFAULT_HISTORY_LIMIT, DEFAULT_MAX_GENERATIONS, DEFAULT_SAVE_BYTE_LIMIT,
};
use ck_session::StageLimits;

pub const STRICT_SOURCE_BUDGET: u64 = 512 << 20;
pub const STRICT_SESSION_BUDGET: u64 = 512 << 20;
pub const FULL_SINGLE_GEN_SESSION_BUDGET: u64 = 3584 << 20;
pub const FULL_TWO_GEN_SESSION_BUDGET: u64 = 5120 << 20;
pub const MIN_EXPLICIT_SESSION_BUDGET: u64 = 1 << 20;
pub const MAX_EXPLICIT_SESSION_BUDGET: u64 = 7168 << 20;
pub const MAX_EXPLICIT_GENERATIONS: usize = 4;
pub const FULL_REGISTRY_BYTES: u64 = 3072 << 20;
pub const FULL_STRUCTURAL_BYTES: u64 = 64 << 20;
pub const FULL_MAX_FORMS: usize = 2_200_000;
pub const FULL_COMPATIBLE_WORKERS: usize = 4;
pub const FULL_COMPATIBLE_BATCH: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoadProfile {
    #[default]
    StrictDefault,
    FullStandalone,
    FullCompatibleCk111246,
}

impl LoadProfile {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "strict" => Some(Self::StrictDefault),
            "full" => Some(Self::FullStandalone),
            "full-ck-1.11.246" => Some(Self::FullCompatibleCk111246),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::StrictDefault => "strict",
            Self::FullStandalone => "full",
            Self::FullCompatibleCk111246 => "full-ck-1.11.246",
        }
    }

    pub fn stage_limits(self) -> StageLimits {
        match self {
            Self::StrictDefault => StageLimits::default(),
            Self::FullStandalone => StageLimits {
                registry_bytes: FULL_REGISTRY_BYTES,
                structural_bytes: FULL_STRUCTURAL_BYTES,
                forms: FULL_MAX_FORMS,
                compact_opaque_records: true,
                ..StageLimits::default()
            },
            Self::FullCompatibleCk111246 => StageLimits {
                registry_bytes: FULL_REGISTRY_BYTES,
                structural_bytes: FULL_STRUCTURAL_BYTES,
                forms: FULL_MAX_FORMS,
                compact_opaque_records: true,
                ck_1_11_246: true,
                prep_workers: FULL_COMPATIBLE_WORKERS,
                prep_batch_size: FULL_COMPATIBLE_BATCH,
                ..StageLimits::default()
            },
        }
    }

    pub fn single_generation_session_budget(self) -> u64 {
        match self {
            Self::StrictDefault => STRICT_SESSION_BUDGET,
            Self::FullStandalone | Self::FullCompatibleCk111246 => FULL_SINGLE_GEN_SESSION_BUDGET,
        }
    }

    pub fn two_generation_session_budget(self) -> u64 {
        match self {
            Self::StrictDefault => STRICT_SESSION_BUDGET,
            Self::FullStandalone | Self::FullCompatibleCk111246 => FULL_TWO_GEN_SESSION_BUDGET,
        }
    }

    pub fn document_config(self) -> DocumentConfig {
        DocumentConfig {
            profile: self,
            max_generations: DEFAULT_MAX_GENERATIONS,
            source_budget: STRICT_SOURCE_BUDGET,
            session_budget: self.two_generation_session_budget(),
            save_byte_limit: DEFAULT_SAVE_BYTE_LIMIT,
            history_limit: DEFAULT_HISTORY_LIMIT,
            stage_limits: self.stage_limits(),
        }
    }
}

pub fn validate_workers(workers: usize) -> Result<usize, String> {
    if matches!(workers, 1 | 2 | 4 | 6) {
        Ok(workers)
    } else {
        Err("workers must be 1, 2, 4 or 6".into())
    }
}

pub fn validate_batch(batch: usize) -> Result<usize, String> {
    if matches!(batch, 1 | 8 | 32 | 64 | 128 | 256) {
        Ok(batch)
    } else {
        Err("invalid batch size".into())
    }
}

pub fn validate_session_budget(bytes: u64) -> Result<u64, String> {
    if (MIN_EXPLICIT_SESSION_BUDGET..=MAX_EXPLICIT_SESSION_BUDGET).contains(&bytes) {
        Ok(bytes)
    } else {
        Err(format!(
            "session budget must be within {}..={} bytes",
            MIN_EXPLICIT_SESSION_BUDGET, MAX_EXPLICIT_SESSION_BUDGET
        ))
    }
}

pub fn validate_max_generations(max_generations: usize) -> Result<usize, String> {
    if (1..=MAX_EXPLICIT_GENERATIONS).contains(&max_generations) {
        Ok(max_generations)
    } else {
        Err(format!(
            "max generations must be within 1..={}",
            MAX_EXPLICIT_GENERATIONS
        ))
    }
}

pub fn apply_stage_overrides(
    mut limits: StageLimits,
    ck_1_11_246: Option<bool>,
    workers: Option<usize>,
    batch: Option<usize>,
) -> Result<StageLimits, String> {
    if let Some(enabled) = ck_1_11_246 {
        limits.ck_1_11_246 = enabled;
    }
    if let Some(w) = workers {
        limits.prep_workers = validate_workers(w)?;
    }
    if let Some(b) = batch {
        limits.prep_batch_size = validate_batch(b)?;
    }
    Ok(limits)
}

pub fn build_stage_limits(
    profile: LoadProfile,
    ck_1_11_246: Option<bool>,
    workers: Option<usize>,
    batch: Option<usize>,
) -> Result<StageLimits, String> {
    apply_stage_overrides(profile.stage_limits(), ck_1_11_246, workers, batch)
}
