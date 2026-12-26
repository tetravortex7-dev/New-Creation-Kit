use crate::error::HandleError;
use crate::handle::{FormHandle, VersionHandle};
use crate::policy::{
    AmbiguityReason, DeletedVersionPolicy, DuplicateInPluginPolicy, IgnoredVersionPolicy,
    InjectionPolicy, LayerOrderRule, StandaloneWinnerPolicy, TypeConflictPolicy,
    UnconfirmedWinnerReason, WinnerOutcome, WinnerPolicy, WinnerPolicyAuthority,
};
use crate::registry::FormRegistry;
use crate::types::{FormEntry, FormTypeState};

impl FormRegistry {
    pub fn resolve_winner(
        &self,
        handle: FormHandle,
        policy: &WinnerPolicy,
    ) -> Result<WinnerOutcome, HandleError> {
        let form = self.form(handle)?;
        match policy {
            WinnerPolicy::RequireConfirmedTypeRule(table) => match &form.type_state {
                FormTypeState::Conflicting { .. } => Ok(WinnerOutcome::UnconfirmedPolicy {
                    reason: UnconfirmedWinnerReason::ConflictingRecordTypes,
                    contribution_count: form.versions.len(),
                }),
                FormTypeState::Uniform(record_type) => match table.get(*record_type) {
                    None => Ok(WinnerOutcome::UnconfirmedPolicy {
                        reason: UnconfirmedWinnerReason::NoConfirmedTypeRule {
                            record_type: *record_type,
                        },
                        contribution_count: form.versions.len(),
                    }),
                    Some(rule) => Ok(self.evaluate_standalone_policy(
                        form,
                        rule.evaluation,
                        WinnerPolicyAuthority::ConfirmedTypeRule {
                            rule_id: rule.rule_id,
                        },
                    )),
                },
            },
            WinnerPolicy::ExplicitStandalone(eval) => Ok(self.evaluate_standalone_policy(
                form,
                *eval,
                WinnerPolicyAuthority::StandaloneExplicitNonCk,
            )),
        }
    }

    fn evaluate_standalone_policy(
        &self,
        form: &FormEntry,
        eval: StandaloneWinnerPolicy,
        authority: WinnerPolicyAuthority,
    ) -> WinnerOutcome {
        let count = form.versions.len();
        match eval.type_conflict_policy {
            TypeConflictPolicy::RejectAsConflict => {
                if form.type_state.is_conflicting() {
                    return WinnerOutcome::Ambiguous {
                        reason: AmbiguityReason::ConflictingRecordTypes,
                        contribution_count: count,
                        authority,
                    };
                }
            }
        }

        let mut per_plugin_selected: Vec<VersionHandle> = Vec::new();
        let mut idx = 0usize;
        while idx < form.versions.len() {
            let first_vh = form.versions[idx];
            let first_ver = self
                .versions
                .get(first_vh.into_raw())
                .expect("valid version");
            let current_plugin = first_ver.plugin_idx;
            let mut end = idx + 1;
            while end < form.versions.len() {
                let next_ver = self
                    .versions
                    .get(form.versions[end].into_raw())
                    .expect("valid version");
                if next_ver.plugin_idx != current_plugin {
                    break;
                }
                end += 1;
            }

            let plugin_slice = &form.versions[idx..end];
            for &vh in plugin_slice {
                let ver = self.versions.get(vh.into_raw()).expect("valid version");
                match eval.injection_policy {
                    InjectionPolicy::AllowConfirmedRejectUnverified => {
                        if ver.contribution_kind.is_unverified_foreign() {
                            return WinnerOutcome::Ambiguous {
                                reason: AmbiguityReason::UnverifiedForeignContribution,
                                contribution_count: count,
                                authority,
                            };
                        }
                    }
                    InjectionPolicy::AllowConfirmedAndUnverified => {}
                    InjectionPolicy::RejectAllInjections => {
                        if ver.contribution_kind.is_confirmed_injection() {
                            return WinnerOutcome::Ambiguous {
                                reason: AmbiguityReason::InjectionDisallowed,
                                contribution_count: count,
                                authority,
                            };
                        }
                        if ver.contribution_kind.is_unverified_foreign() {
                            return WinnerOutcome::Ambiguous {
                                reason: AmbiguityReason::UnverifiedForeignContribution,
                                contribution_count: count,
                                authority,
                            };
                        }
                    }
                }
            }

            let mut eligible_in_plugin: Vec<VersionHandle> = Vec::new();
            for &vh in plugin_slice {
                let ver = self.versions.get(vh.into_raw()).expect("valid version");
                let is_ignored = ver.raw_flags().is_ignored();
                match eval.ignored_policy {
                    IgnoredVersionPolicy::ExcludeIgnored => {
                        if !is_ignored {
                            eligible_in_plugin.push(vh);
                        }
                    }
                    IgnoredVersionPolicy::FailOnIgnored => {
                        if is_ignored {
                            return WinnerOutcome::Ambiguous {
                                reason: AmbiguityReason::IgnoredVersionPresent,
                                contribution_count: count,
                                authority,
                            };
                        }
                        eligible_in_plugin.push(vh);
                    }
                    IgnoredVersionPolicy::IncludeIgnored => {
                        eligible_in_plugin.push(vh);
                    }
                }
            }

            if eligible_in_plugin.len() > 1 {
                match eval.duplicate_in_plugin {
                    DuplicateInPluginPolicy::RejectAsAmbiguous => {
                        return WinnerOutcome::Ambiguous {
                            reason: AmbiguityReason::DuplicateInSamePlugin,
                            contribution_count: count,
                            authority,
                        };
                    }
                    DuplicateInPluginPolicy::PreferFirstInPlugin => {
                        per_plugin_selected.push(eligible_in_plugin[0]);
                    }
                    DuplicateInPluginPolicy::PreferLastInPlugin => {
                        per_plugin_selected.push(*eligible_in_plugin.last().expect("non-empty"));
                    }
                }
            } else if let Some(&only) = eligible_in_plugin.first() {
                per_plugin_selected.push(only);
            }

            idx = end;
        }

        let selected = match eval.order_rule {
            LayerOrderRule::LastEligibleInLoadOrder => per_plugin_selected.last().copied(),
        };

        let Some(winner_vh) = selected else {
            return WinnerOutcome::AllVersionsIgnored {
                contribution_count: count,
                authority,
            };
        };

        let winner_ver = self
            .versions
            .get(winner_vh.into_raw())
            .expect("valid version");
        if winner_ver.raw_flags().is_deleted() {
            match eval.deleted_policy {
                DeletedVersionPolicy::TombstoneIfWinning => WinnerOutcome::Deleted {
                    tombstone: winner_vh,
                    authority,
                },
                DeletedVersionPolicy::FailOnDeleted => WinnerOutcome::Ambiguous {
                    reason: AmbiguityReason::DeletedVersionPresent,
                    contribution_count: count,
                    authority,
                },
            }
        } else {
            WinnerOutcome::ActiveWinner {
                version: winner_vh,
                authority,
            }
        }
    }
}
