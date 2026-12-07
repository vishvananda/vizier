use vizier_rules::{ActionKind, Operation, ProgramKind, QueryKind, ValueType};

use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, SourceTapCondition, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("controlled tapped entry untap");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.subject != TriggerSubject::EnteredTappedPermanent
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.object_filter.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .primary_program()
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [entered, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: current,
            kind: QueryKind::CurrentObject,
            inputs: current_inputs,
        },
        Operation::AsTarget {
            out: target,
            input: current_input,
        },
        Operation::ConstBool {
            out: tapped,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: tap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || entered.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || current.value_type != ValueType::Object
        || target.value_type != ValueType::Target
        || tapped.value_type != ValueType::Bool
        || current_inputs.as_slice() != [*entered]
        || current_input != current
        || tap_inputs.as_slice() != [*target, *tapped]
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever a permanent you control enters tapped, untap it.".to_owned(),
    )])
}
