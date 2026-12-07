use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, Register, ValueType};

const SOURCE_ATTACK_DRAW_TEXT: &str = "Whenever this creature attacks, draw a card.";

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source attacks controller draw");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    if !is_unqualified_source_attack(ability)
        || program.kind != ProgramKind::TriggerResolution
        || program.parameters != [player]
        || !program.captures.is_empty()
        || program.operations
            != [
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, count],
                },
                Operation::Return,
            ]
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        SOURCE_ATTACK_DRAW_TEXT.to_owned(),
    )])
}

pub(in crate::rules_text) fn is_unqualified_source_attack(ability: &AbilityDefinition) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    ability.kind == crate::AbilityKind::Triggered
        && ability.active_zones.zones == [crate::AbilityZone::Battlefield]
        && ability.activation.is_none()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.observation_condition.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && trigger.event == TriggerEventKind::AttackersDeclared
        && trigger.subject == TriggerSubject::Source
        && trigger.controller_scope == TriggerControllerScope::SourceController
        && trigger.object_filter.is_none()
        && !trigger.exclude_source
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.captures.is_empty()
        && ability.targets.is_empty()
}
