use std::collections::HashMap;

use ck_format::FourCc;

use crate::handle::VersionHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LayerOrderRule {
    LastEligibleInLoadOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IgnoredVersionPolicy {
    ExcludeIgnored,
    FailOnIgnored,
    IncludeIgnored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeletedVersionPolicy {
    TombstoneIfWinning,
    FailOnDeleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DuplicateInPluginPolicy {
    RejectAsAmbiguous,
    PreferFirstInPlugin,
    PreferLastInPlugin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InjectionPolicy {
    AllowConfirmedRejectUnverified,
    AllowConfirmedAndUnverified,
    RejectAllInjections,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeConflictPolicy {
    RejectAsConflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StandaloneWinnerPolicy {
    pub order_rule: LayerOrderRule,
    pub ignored_policy: IgnoredVersionPolicy,
    pub deleted_policy: DeletedVersionPolicy,
    pub duplicate_in_plugin: DuplicateInPluginPolicy,
    pub injection_policy: InjectionPolicy,
    pub type_conflict_policy: TypeConflictPolicy,
}

impl StandaloneWinnerPolicy {
    pub const fn strict_last_eligible() -> Self {
        Self {
            order_rule: LayerOrderRule::LastEligibleInLoadOrder,
            ignored_policy: IgnoredVersionPolicy::ExcludeIgnored,
            deleted_policy: DeletedVersionPolicy::TombstoneIfWinning,
            duplicate_in_plugin: DuplicateInPluginPolicy::RejectAsAmbiguous,
            injection_policy: InjectionPolicy::AllowConfirmedRejectUnverified,
            type_conflict_policy: TypeConflictPolicy::RejectAsConflict,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedTypeRule {
    pub rule_id: &'static str,
    pub record_type: FourCc,
    pub evaluation: StandaloneWinnerPolicy,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfirmedRuleTable {
    rules: HashMap<FourCc, ConfirmedTypeRule>,
}

impl ConfirmedRuleTable {
    pub fn empty() -> Self {
        Self {
            rules: HashMap::new(),
        }
    }

    pub fn insert(&mut self, rule: ConfirmedTypeRule) -> Option<ConfirmedTypeRule> {
        self.rules.insert(rule.record_type, rule)
    }

    pub fn get(&self, record_type: FourCc) -> Option<&ConfirmedTypeRule> {
        self.rules.get(&record_type)
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WinnerPolicy {
    RequireConfirmedTypeRule(ConfirmedRuleTable),
    ExplicitStandalone(StandaloneWinnerPolicy),
}

impl Default for WinnerPolicy {
    fn default() -> Self {
        Self::RequireConfirmedTypeRule(ConfirmedRuleTable::empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WinnerPolicyAuthority {
    Unconfirmed,
    StandaloneExplicitNonCk,
    ConfirmedTypeRule { rule_id: &'static str },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnconfirmedWinnerReason {
    NoConfirmedTypeRule { record_type: FourCc },
    ConflictingRecordTypes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmbiguityReason {
    ConflictingRecordTypes,
    DuplicateInSamePlugin,
    IgnoredVersionPresent,
    DeletedVersionPresent,
    UnverifiedForeignContribution,
    InjectionDisallowed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinnerOutcome {
    ActiveWinner {
        version: VersionHandle,
        authority: WinnerPolicyAuthority,
    },
    Deleted {
        tombstone: VersionHandle,
        authority: WinnerPolicyAuthority,
    },
    AllVersionsIgnored {
        contribution_count: usize,
        authority: WinnerPolicyAuthority,
    },
    Ambiguous {
        reason: AmbiguityReason,
        contribution_count: usize,
        authority: WinnerPolicyAuthority,
    },
    UnconfirmedPolicy {
        reason: UnconfirmedWinnerReason,
        contribution_count: usize,
    },
}

impl WinnerOutcome {
    pub const fn active_version(&self) -> Option<VersionHandle> {
        match self {
            Self::ActiveWinner { version, .. } => Some(*version),
            _ => None,
        }
    }

    pub const fn authority(&self) -> WinnerPolicyAuthority {
        match self {
            Self::ActiveWinner { authority, .. }
            | Self::Deleted { authority, .. }
            | Self::AllVersionsIgnored { authority, .. }
            | Self::Ambiguous { authority, .. } => *authority,
            Self::UnconfirmedPolicy { .. } => WinnerPolicyAuthority::Unconfirmed,
        }
    }
}
