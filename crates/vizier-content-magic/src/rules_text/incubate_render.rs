//! Decode the typed creation action; never consult imported Oracle text.
use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, CharacteristicCount, DefinitionCatalog,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, Program, QueryKind, Register, ValueType};

#[derive(Clone, Copy, PartialEq, Eq)]
enum IncubationAmount {
    Fixed(i64),
    ControlledLands,
    SourcePower,
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let mut amounts = Vec::new();
    let move_first = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RelocateObject | ActionKind::CounteredObjectRelocation,
                ..
            }
        )
    });
    let mut exile_first = false;
    for operation in &program.operations {
        if let Operation::ApplyAction {
            kind: ActionKind::Incubate,
            inputs,
            ..
        } = operation
        {
            let [definition, player, amount] = inputs.as_slice() else {
                return Err(invalid());
            };
            if definition.value_type != ValueType::Definition
                || player.value_type != ValueType::Player
            {
                return Err(invalid());
            }
            amounts.push(decode_amount(program, &decoder, *amount).ok_or_else(invalid)?);
        } else if let Operation::ResolveRegion {
            kind: vizier_rules::RegionKind::Exile,
            ..
        } = operation
        {
            exile_first = true;
        }
    }
    let Some(amount) = amounts.first().copied() else {
        return Err(invalid());
    };
    if amounts.len() > 2 || amounts.iter().any(|value| *value != amount) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        if trigger.subject != TriggerSubject::Source {
            return Err(invalid());
        }
        output.text("When ");
        if catalog
            .registries
            .subtypes
            .id_for("Vehicle")
            .is_some_and(|id| face.type_line.subtypes.contains(&id))
        {
            output.text("this Vehicle");
        } else {
            output.extend(object_subject(catalog, face, false));
        }
        output.text(if trigger.to_zone == Some(AbilityZone::Battlefield) {
            " enters, incubate "
        } else if trigger.from_zone == Some(AbilityZone::Battlefield)
            && trigger.to_zone == Some(AbilityZone::Graveyard)
        {
            " dies, incubate "
        } else {
            return Err(invalid());
        });
    } else {
        if ability.activation.is_some() {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        if exile_first {
            let [target] = ability.targets.as_slice() else {
                return Err(invalid());
            };
            output.text("Exile target ");
            output.extend(target_phrase(catalog, target)?);
            output.text(". ");
        }
        if move_first && !exile_first {
            let mut movement = program.clone();
            movement.operations.retain(|operation| {
                !matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::Incubate,
                        ..
                    }
                )
            });
            let movement_decoder = ProgramDecoder::new(&movement)?;
            output.extend(super::action_render::render_zone_move_with_decoder(
                catalog,
                face,
                ability,
                &movement_decoder,
            )?);
            output.text(" ");
        }
        output.text("Incubate ");
    }
    if let IncubationAmount::Fixed(amount) = amount {
        output.text(amount.to_string());
    } else {
        output.text("X");
    }
    if amounts.len() == 2 {
        output.text(" twice");
    }
    match amount {
        IncubationAmount::Fixed(amount) => {
            output.text(".");
            let word = super::vocabulary::cardinal_word(amount)
                .map_or_else(|| amount.to_string(), str::to_owned);
            let word = if amount == 1 { "a".to_owned() } else { word };
            let counters = if amount == 1 { "counter" } else { "counters" };
            output.text(format!(
                " (Create an Incubator token with {word} +1/+1 {counters} on it"
            ));
        }
        IncubationAmount::ControlledLands
            if ability.trigger.is_none()
                && ability.activation.is_none()
                && !move_first
                && amounts.len() == 2 =>
        {
            output.text(", where X is the number of lands you control. (To incubate X, create an Incubator token with X +1/+1 counters on it");
        }
        IncubationAmount::SourcePower
            if ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.from_zone == Some(AbilityZone::Battlefield)
                    && trigger.to_zone == Some(AbilityZone::Graveyard)
            }) && amounts.len() == 1 =>
        {
            output.text(
                ", where X is its power. (Create an Incubator token with X +1/+1 counters on it",
            );
        }
        IncubationAmount::ControlledLands | IncubationAmount::SourcePower => return Err(invalid()),
    }
    output.text(" and \"{2}: Transform this token.\" It transforms into a 0/0 Phyrexian artifact creature.)");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn decode_amount(
    program: &Program,
    decoder: &ProgramDecoder<'_>,
    amount: Register,
) -> Option<IncubationAmount> {
    if let Some(value) = decoder.core.integers().get(&amount) {
        return Some(IncubationAmount::Fixed(*value));
    }
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::Query { out, kind, inputs } if *out == amount => {
                match (kind, inputs.as_slice()) {
                    (QueryKind::ObjectPower, [source])
                        if source.value_type == ValueType::Object
                            && program.parameters.contains(source) =>
                    {
                        Some(IncubationAmount::SourcePower)
                    }
                    (QueryKind::ObjectCharacteristicCount, [source, selector])
                        if source.value_type == ValueType::Object
                            && program.parameters.contains(source)
                            && decoder.core.integers().get(selector)
                                == Some(
                                    &CharacteristicCount::SourceControllerLands.runtime_tag(),
                                ) =>
                    {
                        Some(IncubationAmount::ControlledLands)
                    }
                    _ => None,
                }
            }
            _ => None,
        })
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("incubate creation")
}
