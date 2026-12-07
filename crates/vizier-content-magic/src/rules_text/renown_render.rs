//! Decode and render CR 702.112 from the typed trigger and action operands.
use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, NumberToken};
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerConditionDefinition, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("renown trigger and action");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::Damage
        || !trigger.additional_events.is_empty()
        || trigger.subject != TriggerSubject::SourceCombatDamage
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.intervening_condition != Some(TriggerConditionDefinition::SourceNotRenowned)
        || trigger.condition_program.is_some()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [
        Operation::ConstInt {
            out: quantity,
            value: amount,
        },
        Operation::ApplyAction {
            kind: ActionKind::Renown,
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
        || program.parameters
            != [
                Register::new(0, ValueType::Target),
                Register::new(1, ValueType::Player),
            ]
        || *quantity != Register::new(2, ValueType::Int)
        || *amount < 0
        || inputs.as_slice() != [program.parameters[0], *quantity]
    {
        return Err(invalid());
    }
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("Renown ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(*amount),
        style: NumberStyle::Digits,
    }));
    if mechanic.external_id.ends_with(".reminder") {
        output.text(
            " (When this creature deals combat damage to a player, if it isn't renowned, put ",
        );
        if *amount == 1 {
            output.text("a");
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(*amount),
                style: NumberStyle::Word,
            }));
        }
        output.text(if *amount == 1 {
            " +1/+1 counter"
        } else {
            " +1/+1 counters"
        });
        output.text(" on it and it becomes renowned.)");
    }
    Ok(output.finish())
}
