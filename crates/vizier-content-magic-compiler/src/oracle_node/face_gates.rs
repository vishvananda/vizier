//! Rules of a face that reads several of its lowered abilities together.
//! Each question is about what one casting of the face announces and pays.

use super::{NodeAbility, NodeDeclaration, NodeGroup};
use crate::{AdditionalCostExtension, AdditionalCostSpec};
use vizier_content_magic::StaticCostModifier;
use vizier_rules::{Operation, Program, ProposalKind};

/// A casting condition limits when the spell can be cast. It adds no cost
/// and no announcement (rule 601.3).
pub(crate) fn casting_restriction(ability: &NodeAbility) -> bool {
    matches!(ability, NodeAbility::Group(group)
        if matches!(group.declaration, Some(NodeDeclaration::Restriction(_)))
            || group
                .catalog
                .is_some_and(|(_, mechanic)| mechanic == super::casting::CAST_CONDITION_MECHANIC))
}

/// "This spell can't be countered." It is a rule of the spell on the stack
/// and announces nothing (rule 701.6a).
pub(crate) fn uncounterable_declaration(ability: &NodeAbility) -> bool {
    matches!(ability, NodeAbility::Static(node)
    if matches!(
        vizier_content_magic::decode_static_restriction(&node.program),
        Ok(vizier_content_magic::StaticRestriction::SpellCantBeCountered)
    ))
}

/// A cast group that leaves a flashback cast unchanged. The total cost of a
/// flashback cast takes the additional costs and the reductions of the
/// spell (rules 601.2f and 702.34a).
pub(crate) fn joins_flashback(group: &NodeGroup) -> bool {
    match &group.declaration {
        // This permission only changes when the spell can be proposed.
        // Both zones use the same target check before paying (601.3b).
        Some(NodeDeclaration::Restriction(
            crate::CardCastingRestriction::FlashIfTargetsControlledPermanent,
        )) => true,
        Some(NodeDeclaration::AdditionalCosts(costs)) => {
            !costs.is_empty() && costs.iter().all(mandatory_object_cost)
        }
        None => {
            !group.parts.is_empty() && group.parts.iter().all(|part| self_reduction(&part.ability))
        }
        Some(_) => false,
    }
}

fn mandatory_object_cost(cost: &AdditionalCostSpec) -> bool {
    matches!(
        cost,
        AdditionalCostSpec::Sacrifice(_)
            | AdditionalCostSpec::Extension(
                AdditionalCostExtension::DiscardChosenCard
                    | AdditionalCostExtension::TapPermanentCount { .. }
                    | AdditionalCostExtension::SacrificeAnyNumber(_)
            )
    )
}

fn self_reduction(ability: &NodeAbility) -> bool {
    let NodeAbility::Static(ability) = ability else {
        return false;
    };
    matches!(
        vizier_content_magic::decode_static_cost_modifier(&ability.program),
        Ok(StaticCostModifier::SelfSpellReductionByCount { .. }
            | StaticCostModifier::SelfSpellReductionIfBargained { .. }
            | StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
            | StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. }
            | StaticCostModifier::SelfSpellReductionIfControlsSubtype { .. }
            | StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
            | StaticCostModifier::SelfSpellReductionIfCondition { .. }
            | StaticCostModifier::SelfSpellReductionIfTargetMatches { .. }
            | StaticCostModifier::SelfSpellIncreaseIfTargetMatches { .. })
    )
}

/// Whether a program does one thing, which is to move one object. An owner
/// that replaces such a program drops no other instruction.
pub(crate) fn only_moves_one_object(program: &Program) -> bool {
    let mut effects = program.operations.iter().filter(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent { .. }
                | Operation::ProposeEventWithResult { .. }
                | Operation::ProposeZoneMoveThen { .. }
                | Operation::ApplyAction { .. }
                | Operation::NativeCall { .. }
                | Operation::PayCost { .. }
                | Operation::Choose { .. }
                | Operation::If { .. }
                | Operation::ForEach { .. }
        )
    });
    matches!(
        effects.next(),
        Some(Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            ..
        })
    ) && effects.next().is_none()
}
