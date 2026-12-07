use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, SourceTapCondition, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, Operation, ProgramKind, Register, ValueType,
};

pub(super) fn render_attached_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = super::trigger(ability)?;
    if trigger.event != TriggerEventKind::Damage
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.object_filter != Some(TargetPredicate::OpponentPlayer)
        || trigger.intervening_condition.is_some()
        || !valid_optional_draw(catalog, ability)?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached creature opponent-damage optional draw",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(super::super::fragments::attached_subject(
        catalog, face, false,
    )?);
    output.text(" deals damage to an opponent, you may draw a card.");
    Ok(output.finish())
}

pub(super) fn render_source_combat_damage(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = super::trigger(ability)?;
    if trigger.event != TriggerEventKind::Damage
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::SourceCombatDamage
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.intervening_condition.is_some()
        || !valid_optional_draw(catalog, ability)?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat-damage optional draw",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever this creature deals combat damage to a player, you may draw a card.");
    Ok(output.finish())
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "optional damage draw resolution program",
        ))
}

fn valid_optional_draw(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<bool, RulesTextErrorKind> {
    let trigger = super::trigger(ability)?;
    let program = resolution_program(catalog, ability)?;
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    Ok(trigger.additional_events.is_empty()
        && trigger.condition_program.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && !trigger.exclude_source
        && trigger.captures.is_empty()
        && ability.targets.is_empty()
        && program.kind == ProgramKind::TriggerResolution
        && program.parameters == [player]
        && program.captures
            == [CaptureSpec {
                tag: 0,
                kind: CaptureKind::ControllerAtCreation,
                value_type: ValueType::Player,
            }]
        && program.operations
            == [
                Operation::Capture {
                    capture_tag: 0,
                    value: player,
                },
                Operation::ConstInt {
                    out: amount,
                    value: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::MayDrawCards,
                    inputs: vec![player, amount],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ])
}
