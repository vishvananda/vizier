#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;
use vizier_core::PlayerId;
use vizier_magic::state::{GameInt, ModeId};
use vizier_magic::{
    AnalysisHandle, SemanticPendingModes, SemanticPendingTargetGroup, SemanticPendingTargets,
    SemanticPendingVariables, SemanticReferenceTarget,
};
use vizier_protocol::vizier::recipient::v1 as proto;

use super::super::variable_domain;
use super::{
    WireError, Wired, decode_reference, decode_semantic_target, encode_cast_face,
    encode_pending_subject, encode_semantic_target, entry_values, ids, invalid, object_group,
    payment, references, required, semantic_cast_subject, semantic_references,
};
use crate::wire::target_relation_rule;

pub(super) fn encode_pending_variables(
    value: &SemanticPendingVariables,
) -> Wired<proto::PendingVariables> {
    let (subject, subject_kind, ability_ordinal) = encode_pending_subject(value.subject);
    Ok(proto::PendingVariables {
        entry_values: entry_values::encode_choices(&value.entry_values),
        effect_entry: value.effect_entry,
        entry_integers: value
            .entry_integers
            .iter()
            .map(|value| value.get())
            .collect(),
        prior: value.prior.iter().map(object_group::encode_prior).collect(),
        cast_face: encode_cast_face(value.subject),
        subject,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        variables: value
            .variables
            .iter()
            .map(|variable| proto::VariableBound {
                id: variable.id.0,
                minimum: variable.minimum.get(),
                maximum: variable.maximum.get(),
                allowed_values: variable_domain::encode_values(variable),
            })
            .collect(),
        announcement: Some(references(&value.announcement)?),
        ability_ordinal,
        mana_ability: value
            .mana_ability
            .as_ref()
            .map(payment::encode_suspended_mana_ability)
            .transpose()?,
    })
}

pub(super) fn encode_pending_targets(
    value: &SemanticPendingTargets,
) -> Wired<proto::PendingTargets> {
    use vizier_magic::SemanticTargetChoicePurpose as Purpose;
    let (subject, subject_kind, ability_ordinal) = encode_pending_subject(value.subject);
    let (purpose, entry_aura, entry_mode_position) = match value.purpose {
        Purpose::Targets => (1, None, None),
        Purpose::CounterDistribution => (8, None, None),
        Purpose::EntryDefender => (6, None, None),
        Purpose::EntryHost => (9, None, None),
        Purpose::EntryAura {
            aura,
            mode_position,
        } => (7, Some(aura.0), mode_position),
        Purpose::Gift => (5, None, None),
        Purpose::TargetChooser => (2, None, None),
        Purpose::ResolutionOpponent => (3, None, None),
        Purpose::ResolutionNumber => (4, None, None),
        Purpose::ModeChooser => (10, None, None),
        Purpose::CostRecipient => (11, None, None),
    };
    Ok(proto::PendingTargets {
        ordered_triggers: super::trigger_order::encode_queue(&value.ordered_triggers)?,
        entry_values: entry_values::encode_choices(&value.entry_values),
        entry_integers: value
            .entry_integers
            .iter()
            .map(|value| value.get())
            .collect(),
        entry_defenders: value
            .entry_defenders
            .iter()
            .map(encode_semantic_target)
            .collect::<Wired<_>>()?,
        purpose,
        entry_aura,
        entry_mode_position,
        cast_face: encode_cast_face(value.subject),
        subject,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        groups: value
            .groups
            .iter()
            .map(|group| {
                Ok(proto::PendingTargetGroup {
                    id: group.id,
                    minimum: group.minimum,
                    maximum: group.maximum,
                    ordered: group.ordered,
                    allow_repeated: group.allow_repeated,
                    legal_targets: group
                        .legal_targets
                        .iter()
                        .map(encode_semantic_target)
                        .collect::<Wired<_>>()?,
                    candidate_partitions: group
                        .candidate_partitions
                        .iter()
                        .map(|partition| {
                            Ok(proto::PendingTargetPartition {
                                candidates: partition
                                    .iter()
                                    .map(encode_semantic_target)
                                    .collect::<Wired<_>>()?,
                            })
                        })
                        .collect::<Wired<_>>()?,
                    relations: group
                        .relations
                        .iter()
                        .map(|relation| {
                            let (rule, limit, other_group, members) =
                                target_relation_rule::split(relation, |target, values| {
                                    Ok::<_, WireError>(proto::PendingTargetRelationMember {
                                        target: Some(encode_semantic_target(target)?),
                                        values,
                                    })
                                })?;
                            Ok(proto::PendingTargetRelation {
                                rule,
                                limit,
                                other_group,
                                members,
                            })
                        })
                        .collect::<Wired<_>>()?,
                    division_total: group.division_total,
                    division_at_most: group.division_at_most,
                })
            })
            .collect::<Wired<_>>()?,
        announcement: Some(references(&value.announcement)?),
        ability_ordinal,
    })
}

pub(super) fn encode_pending_modes(modes: &SemanticPendingModes) -> Wired<proto::PendingModes> {
    let (subject, subject_kind, ability_ordinal) = encode_pending_subject(modes.subject);
    Ok(proto::PendingModes {
        suspended_payment: modes
            .suspended_payment
            .as_deref()
            .map(payment::encode_pending_payment)
            .transpose()?,
        mana_ability: modes
            .mana_ability
            .as_ref()
            .map(payment::encode_suspended_mana_ability)
            .transpose()?,
        collect_evidence: modes.collect_evidence.as_ref().map(|(minimum, selected)| {
            proto::PendingEvidenceSelection {
                minimum: u32::from(*minimum),
                selected: selected.iter().map(|handle| handle.0).collect(),
            }
        }),
        offered_cost_ability: modes.offered.map(vizier_content_magic::AbilityDefId::index),
        waiver_declined: modes.waiver_declined,
        gift: match modes.gift {
            vizier_magic::state::GiftPromise::Unannounced => None,
            vizier_magic::state::GiftPromise::Declined => {
                Some(proto::pending_modes::Gift::GiftDeclined(true))
            }
            vizier_magic::state::GiftPromise::Promised(player) => {
                Some(proto::pending_modes::Gift::GiftRecipient(player.0))
            }
        },
        cast_face: encode_cast_face(modes.subject),
        subject,
        subject_kind,
        ability_ordinal,
        command_player: modes.command_player.0,
        decision_player: modes.decision_player.0,
        minimum: modes.minimum,
        maximum: modes.maximum,
        modes: modes.modes.iter().map(|mode| mode.0).collect(),
    })
}

pub(super) fn semantic_pending_modes(value: proto::PendingModes) -> Wired<SemanticPendingModes> {
    Ok(SemanticPendingModes {
        suspended_payment: value
            .suspended_payment
            .map(payment::semantic_pending_payment)
            .transpose()?
            .map(Box::new),
        mana_ability: value
            .mana_ability
            .map(payment::semantic_suspended_mana_ability)
            .transpose()?,
        collect_evidence: value
            .collect_evidence
            .map(|value| {
                Ok::<_, WireError>((
                    u16::try_from(value.minimum).map_err(|_| invalid("graph.evidence.minimum"))?,
                    value
                        .selected
                        .into_iter()
                        .map(|value| {
                            if value == 0 || value > u64::from(u32::MAX) {
                                Err(invalid("graph.evidence.selected"))
                            } else {
                                Ok(AnalysisHandle(value))
                            }
                        })
                        .collect::<Wired<_>>()?,
                ))
            })
            .transpose()?,
        offered: value
            .offered_cost_ability
            .map(vizier_content_magic::AbilityDefId::from_index),
        waiver_declined: value.waiver_declined,
        gift: match value.gift {
            None => vizier_magic::state::GiftPromise::Unannounced,
            Some(proto::pending_modes::Gift::GiftDeclined(true)) => {
                vizier_magic::state::GiftPromise::Declined
            }
            Some(proto::pending_modes::Gift::GiftRecipient(player)) => {
                vizier_magic::state::GiftPromise::Promised(PlayerId(player))
            }
            Some(proto::pending_modes::Gift::GiftDeclined(false)) => {
                return Err(invalid("graph.pending_modes.gift"));
            }
        },
        subject: semantic_cast_subject(
            value.subject,
            value.subject_kind,
            value.ability_ordinal,
            value.cast_face,
            "graph.pending_modes.subject",
        )?,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        minimum: value.minimum,
        maximum: value.maximum,
        modes: value.modes.into_iter().map(ModeId).collect(),
    })
}

pub(super) fn semantic_pending_variables(
    value: proto::PendingVariables,
) -> Wired<SemanticPendingVariables> {
    if value.prior.len() > 1
        || value.entry_integers.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || value.entry_values.len() > 16
        || (!value.effect_entry
            && (!value.entry_integers.is_empty() || !value.entry_values.is_empty()))
        || (value.effect_entry && (!value.prior.is_empty() || value.mana_ability.is_some()))
    {
        return Err(invalid("graph.pending_variables.prior"));
    }
    let variables = SemanticPendingVariables {
        entry_values: entry_values::decode_choices(value.entry_values)?,
        effect_entry: value.effect_entry,
        entry_integers: value.entry_integers.into_iter().map(GameInt::new).collect(),
        prior: value
            .prior
            .into_iter()
            .map(|prior| object_group::decode_prior(prior, "graph.pending_variables.prior"))
            .collect::<Wired<_>>()?,
        subject: semantic_cast_subject(
            value.subject,
            value.subject_kind,
            value.ability_ordinal,
            value.cast_face,
            "graph.pending_variables.subject",
        )?,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        variables: value
            .variables
            .into_iter()
            .map(|variable| {
                variable_domain::decode_domain(
                    variable.id,
                    variable.minimum,
                    variable.maximum,
                    variable.allowed_values,
                )
            })
            .collect::<Wired<_>>()?,
        announcement: semantic_references(required(
            value.announcement,
            "graph.pending_variables.announcement",
        )?)?,
        mana_ability: value
            .mana_ability
            .map(payment::semantic_suspended_mana_ability)
            .transpose()?,
    };
    if let Some(prior) = variables.prior.first() {
        let vizier_magic::SemanticPendingSubject::ResolutionSpell(source) = variables.subject
        else {
            return Err(invalid("graph.pending_variables.prior_subject"));
        };
        if prior.source != Some(source)
            || prior.decision_player != variables.decision_player
            || prior.kind != vizier_magic::ObjectGroupChoiceKind::CostPayment
            || prior.ordered
            || prior.minimum == 0
            || prior.minimum != prior.maximum
            || prior.selected.len() != prior.minimum as usize
            || variables.variables.len() != prior.selected.len()
            || prior
                .selected
                .iter()
                .any(|handle| !prior.candidates.contains(handle))
            || prior
                .selected
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != prior.selected.len()
            || prior
                .candidates
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != prior.candidates.len()
        {
            return Err(invalid("graph.pending_variables.prior"));
        }
    }
    Ok(variables)
}

pub(super) fn semantic_pending_targets(
    value: proto::PendingTargets,
) -> Wired<SemanticPendingTargets> {
    use vizier_magic::SemanticTargetChoicePurpose as Purpose;
    if value.purpose != 7 && (value.entry_aura.is_some() || value.entry_mode_position.is_some()) {
        return Err(invalid("graph.pending_targets.entry_aura"));
    }
    let targets = SemanticPendingTargets {
        ordered_triggers: super::trigger_order::semantic_queue(value.ordered_triggers)?,
        entry_values: entry_values::decode_choices(value.entry_values)?,
        entry_integers: value.entry_integers.into_iter().map(GameInt::new).collect(),
        entry_defenders: value
            .entry_defenders
            .into_iter()
            .map(|target| {
                decode_semantic_target(target, &|reference| {
                    ids::semantic_reference(&decode_reference(reference)?)
                })
            })
            .collect::<Wired<_>>()?,
        purpose: match value.purpose {
            1 => Purpose::Targets,
            6 => Purpose::EntryDefender,
            9 => Purpose::EntryHost,
            7 => Purpose::EntryAura {
                aura: AnalysisHandle(
                    value
                        .entry_aura
                        .filter(|handle| *handle > 0 && u32::try_from(*handle).is_ok())
                        .ok_or_else(|| invalid("graph.pending_targets.entry_aura"))?,
                ),
                mode_position: value.entry_mode_position,
            },
            5 => Purpose::Gift,
            8 => Purpose::CounterDistribution,
            2 => Purpose::TargetChooser,
            3 => Purpose::ResolutionOpponent,
            4 => Purpose::ResolutionNumber,
            10 => Purpose::ModeChooser,
            11 => Purpose::CostRecipient,
            _ => return Err(invalid("graph.pending_targets.purpose")),
        },
        subject: semantic_cast_subject(
            value.subject,
            value.subject_kind,
            value.ability_ordinal,
            value.cast_face,
            "graph.pending_targets.subject",
        )?,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        groups: value
            .groups
            .into_iter()
            .map(|group| {
                let decode_target = |target| {
                    decode_semantic_target(target, &|reference| {
                        ids::semantic_reference(&decode_reference(reference)?)
                    })
                };
                Ok(SemanticPendingTargetGroup {
                    id: group.id,
                    minimum: group.minimum,
                    maximum: group.maximum,
                    ordered: group.ordered,
                    allow_repeated: group.allow_repeated,
                    legal_targets: group
                        .legal_targets
                        .into_iter()
                        .map(&decode_target)
                        .collect::<Wired<_>>()?,
                    candidate_partitions: group
                        .candidate_partitions
                        .into_iter()
                        .map(|partition| {
                            partition
                                .candidates
                                .into_iter()
                                .map(&decode_target)
                                .collect()
                        })
                        .collect::<Wired<_>>()?,
                    relations: group
                        .relations
                        .into_iter()
                        .map(|relation| {
                            target_relation_rule::join(
                                (relation.rule, relation.limit, relation.other_group),
                                relation.members,
                                |member| {
                                    let target = target_relation_rule::present(member.target)?;
                                    Ok((decode_target(target)?, member.values))
                                },
                            )
                        })
                        .collect::<Wired<_>>()?,
                    division_total: group.division_total,
                    division_at_most: group.division_at_most,
                })
            })
            .collect::<Wired<_>>()?,
        announcement: semantic_references(required(
            value.announcement,
            "graph.pending_targets.announcement",
        )?)?,
    };
    if targets.entry_integers.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || targets.entry_defenders.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || (!targets.purpose.asks_entry_question()
            && (!targets.entry_integers.is_empty()
                || !targets.entry_defenders.is_empty()
                || !targets.entry_values.is_empty()))
    {
        return Err(invalid("graph.pending_targets.entry_history"));
    }
    if !matches!(
        targets.purpose,
        Purpose::Targets
            | Purpose::EntryDefender
            | Purpose::EntryHost
            | Purpose::EntryAura { .. }
            | Purpose::CounterDistribution
    ) {
        let [group] = targets.groups.as_slice() else {
            return Err(invalid("graph.pending_targets.player_group"));
        };
        if group.id != 0
            || group.minimum != u32::from(targets.purpose != Purpose::Gift)
            || group.maximum != 1
            || group.ordered
            || group.allow_repeated
            || !group.relations.is_empty()
            || group.division_total.is_some()
            || (group.legal_targets.is_empty() && targets.purpose != Purpose::Gift)
            || group
                .legal_targets
                .iter()
                .filter_map(|target| match target {
                    SemanticReferenceTarget::Player(player) => Some(*player),
                    SemanticReferenceTarget::Object(_)
                    | SemanticReferenceTarget::Team(_)
                    | SemanticReferenceTarget::DepartedAbility => None,
                })
                .collect::<BTreeSet<_>>()
                .len()
                != group.legal_targets.len()
            || group
                .legal_targets
                .iter()
                .any(|target| !matches!(target, SemanticReferenceTarget::Player(_)))
        {
            return Err(invalid("graph.pending_targets.player_group"));
        }
    }
    if targets.purpose == Purpose::CounterDistribution {
        // Group zero is an ordinary division. A positive group names a
        // registered kind and requires one token from a shared domain.
        if let Some(first) = targets.groups.first()
            && first.id != 0
        {
            validate_copied_kinds(&targets.groups, first)?;
            return Ok(targets);
        }
        let [group] = targets.groups.as_slice() else {
            return Err(invalid("graph.pending_targets.counter_distribution"));
        };
        let count = i64::try_from(group.legal_targets.len())
            .map_err(|_| invalid("graph.pending_targets.counter_distribution"))?;
        let total = group
            .division_total
            .filter(|total| *total > 0)
            .ok_or_else(|| invalid("graph.pending_targets.counter_distribution"))?;
        if count == 0
            || count > i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            || group.id != 0
            || group.minimum != 0
            || i64::from(group.maximum) != count.min(total)
            || group.ordered
            || group.allow_repeated
            || !group.candidate_partitions.is_empty()
            || !group.relations.is_empty()
            || group.legal_targets.iter().any(|candidate| {
                !matches!(
                    candidate,
                    SemanticReferenceTarget::Object(
                        vizier_magic::SemanticObjectReference::Present(_)
                    )
                )
            })
        {
            return Err(invalid("graph.pending_targets.counter_distribution"));
        }
    }
    Ok(targets)
}

fn validate_copied_kinds(
    groups: &[SemanticPendingTargetGroup],
    first: &SemanticPendingTargetGroup,
) -> Wired<()> {
    let bad = || invalid("graph.pending_targets.copied_counter_kinds");
    let registered = vizier_content_magic::CounterKind::ALL
        .iter()
        .map(|kind| vizier_magic::counter_kind_id(*kind).0)
        .collect::<BTreeSet<_>>();
    let mut previous = 0;
    let mut candidates = BTreeSet::new();
    if groups.len() > registered.len()
        || first.legal_targets.is_empty()
        || first.legal_targets.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(bad());
    }
    for target in &first.legal_targets {
        let SemanticReferenceTarget::Object(vizier_magic::SemanticObjectReference::Present(handle)) =
            target
        else {
            return Err(bad());
        };
        if !candidates.insert(*handle) {
            return Err(bad());
        }
    }
    for group in groups {
        if group.id <= previous
            || !registered.contains(&group.id)
            || group.minimum != 1
            || group.maximum != 1
            || group.division_total.is_some()
            || group.division_at_most
            || group.ordered
            || group.allow_repeated
            || !group.candidate_partitions.is_empty()
            || !group.relations.is_empty()
            || group.legal_targets != first.legal_targets
        {
            return Err(bad());
        }
        previous = group.id;
    }
    Ok(())
}
