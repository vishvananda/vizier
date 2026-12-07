//! Render an attached-creature damage trigger with a target tied to its recipient.

use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, DefinitionCatalog, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, QueryKind, RegionKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached damage recipient creature return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::AttachedCreatureDamage
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || target.predicate != TargetPredicate::CapturedDamageRecipientCreature
    {
        return Err(invalid());
    }
    validate_movement(program)?;
    Ok(vec![RulesTextToken::Text(
        "Whenever enchanted creature deals damage to a player, return target creature that player controls to its owner's hand.".to_owned(),
    )])
}

fn validate_movement(program: &Program) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("target to its owner's hand");
    let [target, controller, ability] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: moved,
            target_spec: 1,
        },
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        Operation::ConstInt {
            out: ordinal,
            value: 0,
        },
        Operation::ConstBool {
            out: grant,
            value: false,
        },
        Operation::ConstBool {
            out: exile,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::RelocateObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || ability.value_type != ValueType::Ability
        || moved != target
        || owner_inputs.as_slice() != [*target]
        || owner != hand_owner
        || inputs.as_slice()
            != [
                *target,
                *hand,
                *controller,
                *ability,
                *ordinal,
                *grant,
                *exile,
            ]
    {
        return Err(invalid());
    }
    Ok(())
}
