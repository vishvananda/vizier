use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, QueryKind, Register,
    ScheduleBoundaryKind, ValueType,
};

use super::DelayedTiming;
use crate::{EffectCondition, EffectRecipient, ObjectSetSelector};

pub(super) fn linked_object_set_destroy_program(
    selector: &ObjectSetSelector,
    conditions: &[EffectCondition],
    regeneration_allowed_value: bool,
    timing: &DelayedTiming,
) -> Option<Program> {
    let scope = if matches!(timing, DelayedTiming::Boundary(boundary)
        if *boundary == ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End))
        && selector.controller.as_ref() == Some(&EffectRecipient::ActivePlayer)
        && regeneration_allowed_value
        && matches!(
            conditions,
            [
                EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                    player: EffectRecipient::ActivePlayer
                },
                EffectCondition::ObjectDidNotAttackThisTurn,
            ]
        ) {
        DestructionScope::RegistrationTurn
    } else {
        DestructionScope::CapturedPlayer
    };
    object_set_destroy_program(selector, conditions, regeneration_allowed_value, scope)
}

pub(crate) fn registered_turn_object_set_destroy_program(
    selector: &ObjectSetSelector,
    conditions: &[EffectCondition],
    regeneration_allowed: bool,
) -> Option<Program> {
    object_set_destroy_program(
        selector,
        conditions,
        regeneration_allowed,
        DestructionScope::RegistrationTurn,
    )
}

pub(crate) fn end_step_object_set_destroy_program(
    selector: &ObjectSetSelector,
    conditions: &[EffectCondition],
    regeneration_allowed_value: bool,
) -> Option<Program> {
    object_set_destroy_program(
        selector,
        conditions,
        regeneration_allowed_value,
        DestructionScope::Global,
    )
}

pub(crate) fn observed_attack_group_destroy_program(
    selector: &ObjectSetSelector,
    conditions: &[EffectCondition],
    regeneration_allowed_value: bool,
) -> Option<Program> {
    object_set_destroy_program(
        selector,
        conditions,
        regeneration_allowed_value,
        DestructionScope::AttackDeclaration,
    )
}

#[derive(Clone, Copy)]
enum DestructionScope {
    CapturedPlayer,
    Global,
    AttackDeclaration,
    RegistrationTurn,
}

fn object_set_destroy_program(
    selector: &ObjectSetSelector,
    conditions: &[EffectCondition],
    regeneration_allowed_value: bool,
    scope: DestructionScope,
) -> Option<Program> {
    if conditions.len() > usize::from(MAXIMUM_BOUNDED_ITEMS)
        || selector.required_subtypes.len() + selector.excluded_subtypes.len()
            > usize::from(MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let mut registers = crate::compiler_object_set::RegisterAllocator::after(player);
    let attack_group = matches!(
        scope,
        DestructionScope::AttackDeclaration | DestructionScope::RegistrationTurn
    )
    .then(|| registers.next(ValueType::ObjectSet));
    let registered_turn =
        matches!(scope, DestructionScope::RegistrationTurn).then(|| registers.next(ValueType::Int));
    let mut operations = Vec::new();
    let bound_player = (!matches!(scope, DestructionScope::Global))
        .then_some((EffectRecipient::ActivePlayer, player));
    let (selection_operations, objects) =
        crate::compiler_object_set::select_objects(selector, None, bound_player, &mut registers)?;
    operations.extend(selection_operations);
    let object = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    let regeneration_allowed = registers.next(ValueType::Bool);
    let mut object_operations = vec![
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ConstBool {
            out: regeneration_allowed,
            value: regeneration_allowed_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: vec![target, regeneration_allowed],
            continuation_slot: None,
            item_bound: 1,
        },
    ];
    for condition in conditions.iter().rev() {
        let result = registers.next(ValueType::Bool);
        let query = match condition {
            EffectCondition::ObjectAttackedThisTurn
            | EffectCondition::ObjectDidNotAttackThisTurn => {
                let (kind, inputs) = attack_group.map_or_else(
                    || (QueryKind::ObjectAttackedThisTurn, vec![object]),
                    |attackers| (QueryKind::ObjectInSet, vec![object, attackers]),
                );
                Operation::Query {
                    out: result,
                    kind,
                    inputs,
                }
            }
            EffectCondition::ObjectCouldAttackThisTurn => Operation::Query {
                out: result,
                kind: QueryKind::ObjectCouldAttackThisTurn,
                inputs: vec![object],
            },
            EffectCondition::ObjectBlockedOrWasBlockedSinceLastUpkeep
            | EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn
            | EffectCondition::VoidCondition
            | EffectCondition::SourceControllerCelebration
            | EffectCondition::CreaturesDiedThisTurn => return None,
            EffectCondition::ObjectContinuouslyControlledBySinceTurnStart { player: recipient } => {
                if *recipient != EffectRecipient::ActivePlayer || bound_player.is_none() {
                    return None;
                }
                let (kind, inputs) = registered_turn.map_or_else(
                    || {
                        (
                            QueryKind::ObjectContinuouslyControlledBySinceTurnStart,
                            vec![object, player],
                        )
                    },
                    |timestamp| {
                        (
                            QueryKind::ObjectContinuouslyControlledSinceTimestamp,
                            vec![object, player, timestamp],
                        )
                    },
                );
                Operation::Query {
                    out: result,
                    kind,
                    inputs,
                }
            }
            EffectCondition::AbilityActivationsThisTurnAtLeast(_)
            | EffectCondition::SpellCastDuringOwnMainPhase
            | EffectCondition::GiftWasPromised
            | EffectCondition::SpellManaSpentAtLeast { .. }
            | EffectCondition::TriggeringSpellManaSpentAtLeast(_)
            | EffectCondition::SpellWasKicked
            | EffectCondition::SpellProwlPaid
            | EffectCondition::SpellUsedTeamwork
            | EffectCondition::ObjectInRegion { .. }
            | EffectCondition::ObjectSetNonEmpty(_)
            | EffectCondition::ObjectSetCountAtLeast { .. }
            | EffectCondition::ControllerDistinctCreaturePowersAtLeast(_)
            | EffectCondition::ControllerControlsCreaturePowerAtLeast(_)
            | EffectCondition::SourceControllerMaxSpeed
            | EffectCondition::SourceControllerControlsSnowLand
            | EffectCondition::SourceControllerGraveyardCardTypesAtLeast(_)
            | EffectCondition::AttachedObjectIsBasicLand(_)
            | EffectCondition::AttachedObjectHasColor(_)
            | EffectCondition::AttachedObjectControllerControlsAnother(_)
            | EffectCondition::AttachedObjectHasPermanentType(_)
            | EffectCondition::AttachedObjectHasOtherAura
            | EffectCondition::ResolutionObjectHasSubtype(_)
            | EffectCondition::ResolutionObjectMatches(_)
            | EffectCondition::AdditionalCostObjectHasPermanentType(_)
            | EffectCondition::AdditionalCostObjectHasPermanentSubtype(_)
            | EffectCondition::TargetIsGreenCreature
            | EffectCondition::TargetHasColor(_)
            | EffectCondition::SourceControllerIsActivePlayer
            | EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor
            | EffectCondition::OpponentControlsPermanent { .. }
            | EffectCondition::TargetIsSnow
            | EffectCondition::ObjectIsTapped
            | EffectCondition::ObjectIsSuspected
            | EffectCondition::SourceControllerControlsSnowSwamp
            | EffectCondition::ObjectDealtDamageToOpponentThisTurn
            | EffectCondition::TargetHasKeyword(_)
            | EffectCondition::SourceCounterCountAfterChangeAtLeast { .. }
            | EffectCondition::AttachedObjectCounterCountAtLeast { .. }
            | EffectCondition::AttachedObjectCounterCountAfterChangeAtLeast { .. }
            | EffectCondition::SourceCounterCountExact { .. }
            | EffectCondition::SourceCounterCountAtLeast { .. }
            | EffectCondition::OpponentCountersAtLeast(_)
            | EffectCondition::SourceControllerHasCitysBlessing
            | EffectCondition::SourceControllerHasEnduringStory
            | EffectCondition::SourceControllerHandEmpty
            | EffectCondition::SourceControllerHandSizeAtLeast(_)
            | EffectCondition::SourceEquipped
            | EffectCondition::SourcePowerAtLeast(_)
            | EffectCondition::SourceControllerLifeAtMost(_)
            | EffectCondition::SourceControllerControlsOwnCommander
            | EffectCondition::SourceControllerGainedLifeThisTurn
            | EffectCondition::SourceControllerCardsDrawnThisTurnAtLeast(_)
            | EffectCondition::SourceControllerSpellsCastThisTurnAtLeast(_, _)
            | EffectCondition::SourceCountAtLeast { .. }
            | EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(_)
            | EffectCondition::SourceControllerGraveyardCardCountAtLeast(_)
            | EffectCondition::SourceControllerGraveyardFilteredCountAtLeast { .. }
            | EffectCondition::Program(_)
            | EffectCondition::Not(_) => {
                return None;
            }
        };
        let (then_operations, else_operations) =
            if matches!(condition, EffectCondition::ObjectDidNotAttackThisTurn) {
                (Vec::new(), object_operations)
            } else {
                (object_operations, Vec::new())
            };
        object_operations = vec![
            query,
            Operation::If {
                condition: result,
                then_operations,
                else_operations,
            },
        ];
    }
    operations.extend([
        Operation::ForEach {
            collection: objects,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: object_operations,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: match scope {
            DestructionScope::CapturedPlayer => vec![player],
            DestructionScope::Global => Vec::new(),
            DestructionScope::AttackDeclaration => vec![player, attack_group?],
            DestructionScope::RegistrationTurn => vec![player, attack_group?, registered_turn?],
        },
        captures: Vec::new(),
        required_capabilities: {
            let mut capabilities = BTreeSet::from([
                Capability::RegionQuery,
                Capability::CandidateSelection,
                Capability::CoreAction(ActionKind::DestroyObject),
            ]);
            if !conditions.is_empty() {
                capabilities.insert(Capability::StateQuery);
            }
            capabilities
        },
        operations,
    })
}
