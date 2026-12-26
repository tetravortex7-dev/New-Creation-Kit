use ck_masters::{OrderProvenance, PluginKey, PluginSlotClass};

use crate::error::KeyError;
use crate::{
    CANDIDATE_LIGHT_LOWER_BOUND_THRESHOLD, LIGHT_LOCAL_BITS, MAX_LIGHT_SLOT, MAX_REGULAR_SLOT,
    REGULAR_LOCAL_BITS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FormNamespaceClass {
    Regular,
    Light,
}

impl From<PluginSlotClass> for FormNamespaceClass {
    fn from(value: PluginSlotClass) -> Self {
        match value {
            PluginSlotClass::Regular => Self::Regular,
            PluginSlotClass::Light => Self::Light,
        }
    }
}

impl From<FormNamespaceClass> for PluginSlotClass {
    fn from(value: FormNamespaceClass) -> Self {
        match value {
            FormNamespaceClass::Regular => Self::Regular,
            FormNamespaceClass::Light => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyProfileVersion {
    Fallout4CandidateV1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZeroLocalPolicy {
    PreserveAsSpecial,
    Reject,
    Allow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightLowerBoundPolicy {
    UnconfirmedBelow { threshold: u32 },
    ConfirmedMin { min_local: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeEncodingPolicy {
    Unconfirmed,
    ConfirmedRegularOnly,
    ConfirmedRegularAndLightFe12,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeOrderAuthority {
    StandaloneNotRuntimeAuthoritative,
    ExternalOrderUnconfirmedEncoding,
    PolicyConfirmedExternalOrderRegularOnly,
    PolicyConfirmedExternalOrderFull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalValidationOutcome {
    Valid,
    PreserveZeroLocal,
    UnconfirmedLightLowerBound { threshold: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyProfile {
    pub version: KeyProfileVersion,
    pub regular_local_bits: u8,
    pub light_local_bits: u8,
    pub max_regular_slot: u16,
    pub max_light_slot: u16,
    pub zero_local_policy: ZeroLocalPolicy,
    pub regular_min_local: u32,
    pub light_lower_bound: LightLowerBoundPolicy,
    pub runtime_encoding: RuntimeEncodingPolicy,
}

impl KeyProfile {
    pub const fn fallout4_candidate_conservative() -> Self {
        Self {
            version: KeyProfileVersion::Fallout4CandidateV1,
            regular_local_bits: REGULAR_LOCAL_BITS,
            light_local_bits: LIGHT_LOCAL_BITS,
            max_regular_slot: MAX_REGULAR_SLOT,
            max_light_slot: MAX_LIGHT_SLOT,
            zero_local_policy: ZeroLocalPolicy::PreserveAsSpecial,
            regular_min_local: 1,
            light_lower_bound: LightLowerBoundPolicy::UnconfirmedBelow {
                threshold: CANDIDATE_LIGHT_LOWER_BOUND_THRESHOLD,
            },
            runtime_encoding: RuntimeEncodingPolicy::Unconfirmed,
        }
    }

    pub const fn fallout4_confirmed_external(light_min_local: u32) -> Self {
        Self {
            version: KeyProfileVersion::Fallout4CandidateV1,
            regular_local_bits: REGULAR_LOCAL_BITS,
            light_local_bits: LIGHT_LOCAL_BITS,
            max_regular_slot: MAX_REGULAR_SLOT,
            max_light_slot: MAX_LIGHT_SLOT,
            zero_local_policy: ZeroLocalPolicy::PreserveAsSpecial,
            regular_min_local: 1,
            light_lower_bound: LightLowerBoundPolicy::ConfirmedMin {
                min_local: light_min_local,
            },
            runtime_encoding: RuntimeEncodingPolicy::ConfirmedRegularAndLightFe12,
        }
    }

    pub const fn with_regular_local_bits(mut self, bits: u8) -> Self {
        self.regular_local_bits = bits;
        self
    }

    pub const fn with_light_local_bits(mut self, bits: u8) -> Self {
        self.light_local_bits = bits;
        self
    }

    pub const fn with_max_regular_slot(mut self, max_slot: u16) -> Self {
        self.max_regular_slot = max_slot;
        self
    }

    pub const fn with_max_light_slot(mut self, max_slot: u16) -> Self {
        self.max_light_slot = max_slot;
        self
    }

    pub const fn with_zero_local_policy(mut self, policy: ZeroLocalPolicy) -> Self {
        self.zero_local_policy = policy;
        self
    }

    pub const fn with_regular_min_local(mut self, min_local: u32) -> Self {
        self.regular_min_local = min_local;
        self
    }

    pub const fn with_light_lower_bound(mut self, policy: LightLowerBoundPolicy) -> Self {
        self.light_lower_bound = policy;
        self
    }

    pub const fn with_runtime_encoding(mut self, policy: RuntimeEncodingPolicy) -> Self {
        self.runtime_encoding = policy;
        self
    }

    pub const fn regular_max_local(&self) -> u32 {
        bit_mask_u32(self.regular_local_bits)
    }

    pub const fn light_max_local(&self) -> u32 {
        bit_mask_u32(self.light_local_bits)
    }

    pub const fn max_local_for(&self, class: FormNamespaceClass) -> u32 {
        match class {
            FormNamespaceClass::Regular => self.regular_max_local(),
            FormNamespaceClass::Light => self.light_max_local(),
        }
    }

    pub const fn width_bits_for(&self, class: FormNamespaceClass) -> u8 {
        match class {
            FormNamespaceClass::Regular => self.regular_local_bits,
            FormNamespaceClass::Light => self.light_local_bits,
        }
    }

    pub const fn confirmed_allocatable_range(
        &self,
        class: FormNamespaceClass,
    ) -> Option<(u32, u32)> {
        let max_local = self.max_local_for(class);
        match class {
            FormNamespaceClass::Regular => {
                let min_local = if self.regular_min_local == 0
                    && !matches!(self.zero_local_policy, ZeroLocalPolicy::Allow)
                {
                    1
                } else {
                    self.regular_min_local
                };
                if min_local <= max_local {
                    Some((min_local, max_local))
                } else {
                    None
                }
            }
            FormNamespaceClass::Light => match self.light_lower_bound {
                LightLowerBoundPolicy::UnconfirmedBelow { .. } => None,
                LightLowerBoundPolicy::ConfirmedMin { min_local } => {
                    let effective_min = if min_local == 0
                        && !matches!(self.zero_local_policy, ZeroLocalPolicy::Allow)
                    {
                        1
                    } else {
                        min_local
                    };
                    if effective_min <= max_local {
                        Some((effective_min, max_local))
                    } else {
                        None
                    }
                }
            },
        }
    }

    pub const fn runtime_authority(&self, provenance: OrderProvenance) -> RuntimeOrderAuthority {
        match provenance {
            OrderProvenance::StandaloneInputOrderTies => {
                RuntimeOrderAuthority::StandaloneNotRuntimeAuthoritative
            }
            OrderProvenance::ValidatedSuppliedCkOrder => match self.runtime_encoding {
                RuntimeEncodingPolicy::Unconfirmed => {
                    RuntimeOrderAuthority::ExternalOrderUnconfirmedEncoding
                }
                RuntimeEncodingPolicy::ConfirmedRegularOnly => {
                    RuntimeOrderAuthority::PolicyConfirmedExternalOrderRegularOnly
                }
                RuntimeEncodingPolicy::ConfirmedRegularAndLightFe12 => {
                    RuntimeOrderAuthority::PolicyConfirmedExternalOrderFull
                }
            },
        }
    }

    pub fn validate(&self) -> Result<(), KeyError> {
        if self.regular_local_bits == 0 || self.regular_local_bits > REGULAR_LOCAL_BITS {
            return Err(KeyError::InvalidProfile {
                reason: "regular_local_bits must be in 1..=24",
            });
        }
        if self.light_local_bits == 0 || self.light_local_bits > self.regular_local_bits {
            return Err(KeyError::InvalidProfile {
                reason: "light_local_bits must be in 1..=regular_local_bits",
            });
        }
        if self.max_regular_slot > MAX_REGULAR_SLOT {
            return Err(KeyError::InvalidProfile {
                reason: "max_regular_slot must be <= 0xFD",
            });
        }
        if self.max_light_slot > MAX_LIGHT_SLOT {
            return Err(KeyError::InvalidProfile {
                reason: "max_light_slot must be <= 0xFFF",
            });
        }
        if self.regular_min_local > self.regular_max_local() {
            return Err(KeyError::InvalidProfile {
                reason: "regular_min_local exceeds regular_max_local",
            });
        }
        match self.light_lower_bound {
            LightLowerBoundPolicy::ConfirmedMin { min_local } => {
                if min_local > self.light_max_local() {
                    return Err(KeyError::InvalidProfile {
                        reason: "light confirmed min_local exceeds light_max_local",
                    });
                }
            }
            LightLowerBoundPolicy::UnconfirmedBelow { threshold } => {
                if threshold > self.light_max_local().saturating_add(1) {
                    return Err(KeyError::InvalidProfile {
                        reason: "light unconfirmed threshold exceeds light range",
                    });
                }
            }
        }
        if self.runtime_encoding == RuntimeEncodingPolicy::ConfirmedRegularAndLightFe12
            && self.light_local_bits != LIGHT_LOCAL_BITS
        {
            return Err(KeyError::InvalidProfile {
                reason: "FE12 runtime encoding requires light_local_bits == 12",
            });
        }
        Ok(())
    }

    pub(crate) fn check_local_value(
        &self,
        local_value: u32,
        class: FormNamespaceClass,
        target_plugin: Option<&PluginKey>,
    ) -> Result<LocalValidationOutcome, KeyError> {
        let max_allowed = self.max_local_for(class);
        let upper_nonzero_bits = local_value & !max_allowed;
        if upper_nonzero_bits != 0 {
            return Err(KeyError::LocalIdExceedsNamespaceWidth {
                target_plugin: target_plugin.cloned(),
                target_class: class,
                local_value,
                max_allowed,
                upper_nonzero_bits,
            });
        }

        if local_value == 0 {
            return match self.zero_local_policy {
                ZeroLocalPolicy::PreserveAsSpecial => Ok(LocalValidationOutcome::PreserveZeroLocal),
                ZeroLocalPolicy::Reject => Err(KeyError::LocalIdZeroNotAllowed {
                    target_plugin: target_plugin.cloned(),
                    target_class: class,
                }),
                ZeroLocalPolicy::Allow => self.check_lower_bound(local_value, class, target_plugin),
            };
        }

        self.check_lower_bound(local_value, class, target_plugin)
    }

    fn check_lower_bound(
        &self,
        local_value: u32,
        class: FormNamespaceClass,
        target_plugin: Option<&PluginKey>,
    ) -> Result<LocalValidationOutcome, KeyError> {
        match class {
            FormNamespaceClass::Regular => {
                if local_value < self.regular_min_local {
                    return Err(KeyError::LocalIdBelowNamespaceMin {
                        target_plugin: target_plugin.cloned(),
                        target_class: class,
                        local_value,
                        min_allowed: self.regular_min_local,
                    });
                }
                Ok(LocalValidationOutcome::Valid)
            }
            FormNamespaceClass::Light => match self.light_lower_bound {
                LightLowerBoundPolicy::UnconfirmedBelow { threshold } => {
                    if local_value < threshold {
                        Ok(LocalValidationOutcome::UnconfirmedLightLowerBound { threshold })
                    } else {
                        Ok(LocalValidationOutcome::Valid)
                    }
                }
                LightLowerBoundPolicy::ConfirmedMin { min_local } => {
                    if local_value < min_local {
                        return Err(KeyError::LocalIdBelowNamespaceMin {
                            target_plugin: target_plugin.cloned(),
                            target_class: class,
                            local_value,
                            min_allowed: min_local,
                        });
                    }
                    Ok(LocalValidationOutcome::Valid)
                }
            },
        }
    }
}

impl Default for KeyProfile {
    fn default() -> Self {
        Self::fallout4_candidate_conservative()
    }
}

const fn bit_mask_u32(bits: u8) -> u32 {
    if bits == 0 {
        0
    } else if bits >= 32 {
        u32::MAX
    } else {
        (1u32 << bits) - 1
    }
}
