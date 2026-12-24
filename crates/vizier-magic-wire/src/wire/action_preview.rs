use super::{
    WireError,
    client_projection::{decode_target_group, encode_target_group},
};
use crate::{
    VisibleActionPreview, VisibleAttackDemand, VisibleAttackLimit, VisibleAttackOption,
    VisibleBlockGroup, VisibleBlockOption, VisibleCombatLimits, VisibleDecisionSource,
};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

pub(super) fn encode_source(value: &VisibleDecisionSource) -> wire::DecisionSource {
    wire::DecisionSource {
        definition: value.definition.index(),
        ability_ordinal: value.ability_ordinal,
        is_ability: value.is_ability,
    }
}
pub(super) fn decode_source(value: wire::DecisionSource) -> VisibleDecisionSource {
    VisibleDecisionSource {
        definition: vizier_content_magic::CardDefId::from_index(value.definition),
        ability_ordinal: value.ability_ordinal,
        is_ability: value.is_ability,
    }
}
pub(super) fn encode_preview(value: &VisibleActionPreview) -> wire::ActionPreview {
    wire::ActionPreview {
        variables: value
            .variables
            .iter()
            .map(super::variable_domain::encode_variable_range)
            .collect(),
        targets: value.targets.iter().map(encode_target_group).collect(),
        attacks: value
            .attacks
            .iter()
            .map(|a| wire::AttackOption {
                defender_choices: a
                    .defender_choices
                    .iter()
                    .copied()
                    .map(super::attack_defenders::encode_visible)
                    .collect(),
                attacker: a.attacker,
                defender: a.defender.0,
                required: a.required,
                blockers: a.blockers.clone(),
                requirement_count: a.requirement_count,
                other_requirement_count: a.other_requirement_count,
            })
            .collect(),
        attack_limits: value
            .limits
            .attackers
            .iter()
            .map(|limit| wire::AttackLimit {
                defender: limit.defender.map(super::attack_defenders::encode_visible),
                most: limit.most,
            })
            .collect(),
        block_limit: value.limits.blockers,
        attack_requirement_count: value.limits.attack_requirements,
        attack_demands: value
            .limits
            .demands
            .iter()
            .map(|demand| wire::AttackDemand {
                defender: demand
                    .defender
                    .map(|player| core::PlayerId { value: player.0 }),
                count: demand.count,
            })
            .collect(),
        blocks: value
            .blocks
            .iter()
            .map(|b| wire::BlockOption {
                blocker: b.blocker,
                capacity: b.capacity,
                required_count: b.required_count,
                groups: b
                    .groups
                    .iter()
                    .map(|g| wire::BlockGroup {
                        attacker: g.attacker,
                        members: g.members.clone(),
                        requirement_count: g.requirement_count,
                    })
                    .collect(),
            })
            .collect(),
    }
}
pub(super) fn decode_preview(
    value: wire::ActionPreview,
) -> Result<VisibleActionPreview, WireError> {
    Ok(VisibleActionPreview {
        variables: value
            .variables
            .into_iter()
            .map(super::variable_domain::decode_variable_range)
            .collect::<Result<_, WireError>>()?,
        targets: value
            .targets
            .into_iter()
            .map(decode_target_group)
            .collect::<Result<_, _>>()?,
        attacks: value
            .attacks
            .into_iter()
            .map(|a| {
                Ok(VisibleAttackOption {
                    defender_choices: a
                        .defender_choices
                        .into_iter()
                        .map(super::attack_defenders::decode_visible)
                        .collect::<Result<_, _>>()?,
                    attacker: a.attacker,
                    defender: vizier_core::PlayerId(a.defender),
                    required: a.required,
                    blockers: a.blockers,
                    requirement_count: a.requirement_count,
                    other_requirement_count: a.other_requirement_count,
                })
            })
            .collect::<Result<_, WireError>>()?,
        blocks: value
            .blocks
            .into_iter()
            .map(|b| VisibleBlockOption {
                blocker: b.blocker,
                capacity: b.capacity,
                required_count: b.required_count,
                groups: b
                    .groups
                    .into_iter()
                    .map(|g| VisibleBlockGroup {
                        attacker: g.attacker,
                        members: g.members,
                        requirement_count: g.requirement_count,
                    })
                    .collect(),
            })
            .collect(),
        limits: VisibleCombatLimits {
            attackers: value
                .attack_limits
                .into_iter()
                .map(|limit| {
                    Ok(VisibleAttackLimit {
                        defender: limit
                            .defender
                            .map(super::attack_defenders::decode_visible)
                            .transpose()?,
                        most: limit.most,
                    })
                })
                .collect::<Result<_, WireError>>()?,
            blockers: value.block_limit,
            attack_requirements: value.attack_requirement_count,
            demands: value
                .attack_demands
                .into_iter()
                .map(|demand| VisibleAttackDemand {
                    defender: demand
                        .defender
                        .map(|player| vizier_core::PlayerId(player.value)),
                    count: demand.count,
                })
                .collect(),
        },
    })
}
