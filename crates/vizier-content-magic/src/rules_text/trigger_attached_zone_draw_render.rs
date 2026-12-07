use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached zone-change draw");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let expected = match mechanic {
        "trigger.attached_historic_departure_draw"
            if trigger.to_zone.is_none()
                && trigger.object_filter == Some(TargetPredicate::Historic) =>
        {
            (
                "When enchanted permanent leaves the battlefield, if it was historic, draw two cards.",
                2,
            )
        }
        "trigger.attached_creature_dies_draw"
            if trigger.to_zone == Some(AbilityZone::Graveyard)
                && matches!(
                    trigger.object_filter.as_ref(),
                    Some(TargetPredicate::PermanentTypes(types))
                        if types.len() == 1
                            && catalog.registries.card_types.id_for("Creature")
                                == types.first().copied()
                ) =>
        {
            ("When enchanted creature dies, draw a card.", 1)
        }
        _ => return Err(invalid()),
    };
    if ability.kind != AbilityKind::Triggered
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject
            != if mechanic == "trigger.attached_historic_departure_draw" {
                TriggerSubject::AttachedObjectMatching
            } else {
                TriggerSubject::AttachedObject
            }
        || trigger.exclude_source
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || program.kind != ProgramKind::TriggerResolution
        || program.parameters != [player]
        || !program.captures.is_empty()
        || program.operations
            != [
                Operation::ConstInt {
                    out: count,
                    value: expected.1,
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
    Ok(vec![RulesTextToken::Text(expected.0.to_owned())])
}
