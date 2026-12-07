//! Reconstruct an upkeep trigger that copies the attached creature as a token.
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind, TriggerStep};
use vizier_rules::{ActionKind, Operation, ProgramKind, QueryKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::RulesTextErrorKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<super::RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached upkeep copy");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != crate::AbilityKind::Triggered
        || !super::trigger_attached_damage_token_render::unqualified(trigger)
        || ability.activation.is_some()
        || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !trigger.captures.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != crate::TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.object_filter.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    ProgramDecoder::new(program)?;
    let [source, definition, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: attached,
            kind: QueryKind::AttachedObject,
            inputs: attached_inputs,
        },
        Operation::ConstInt {
            out: power,
            value: copied_power,
        },
        Operation::ConstInt {
            out: toughness,
            value: copied_toughness,
        },
        Operation::ApplyAction {
            kind: ActionKind::Copy,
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
        || source.value_type != ValueType::Object
        || definition.value_type != ValueType::Definition
        || controller.value_type != ValueType::Player
        || attached_inputs.as_slice() != [*source]
        || inputs.as_slice() != [*attached, *definition, *controller, *power, *toughness]
        || *copied_power <= 0
        || *copied_toughness <= 0
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text(format!("At the beginning of your upkeep, create a token that's a copy of enchanted creature, except the token is {copied_power}/{copied_toughness}."));
    Ok(output.finish())
}
