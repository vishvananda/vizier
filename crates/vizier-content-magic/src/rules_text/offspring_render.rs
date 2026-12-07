//! Decode offspring's casting cost and its exact copiable 1/1 outcome.
use super::{RulesTextErrorKind, RulesTextToken, decode::ProgramDecoder};
use crate::{AbilityDefinition, DefinitionCatalog, TriggerConditionDefinition};
use vizier_rules::{ActionKind, Operation, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("offspring trigger"))?;
    let Some(TriggerConditionDefinition::SourceOffspringPaid(cost)) =
        trigger.intervening_condition.as_ref()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "offspring paid condition",
        ));
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "offspring copy program",
        ))?;
    ProgramDecoder::new(program)?.require_action(ActionKind::Copy)?;
    let [source, definition, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "offspring operands",
        ));
    };
    let [
        Operation::ConstInt {
            out: power,
            value: 1,
        },
        Operation::ConstInt {
            out: toughness,
            value: 1,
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
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "offspring 1/1 copy",
        ));
    };
    if source.value_type != ValueType::Object
        || definition.value_type != ValueType::Definition
        || controller.value_type != ValueType::Player
        || inputs != &[*source, *definition, *controller, *power, *toughness]
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.subject != crate::TriggerSubject::Source
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "offspring source entry copy",
        ));
    }
    let mut tokens = vec![RulesTextToken::Text("Offspring ".to_owned())];
    if cost.symbols.is_empty() {
        tokens.push(RulesTextToken::Text("{0}".to_owned()));
    }
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(tokens)
}
