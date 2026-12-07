//! Decode an entry energy counter proposal without treating energy as mana.

use crate::{AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog};
use vizier_rules::{Operation, ProposalKind, ValueType};

use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("entry energy counter proposal");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if let Some(count) = crate::energy_cast::amount(program) {
        let mut output = TokenBuilder::default();
        output.text("When ");
        output.extend(object_subject(catalog, face, false));
        output.text(" enters, you get ");
        output.text("{E}".repeat(count as usize));
        output.text(". Then if you cast it from your hand, exile cards from the top of your library until you exile a nonland card. You may cast that card by paying an amount of {E} equal to its mana value rather than paying its mana cost.");
        return Ok(output.finish());
    }
    let [player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstInt {
            out: kind,
            value: kind_value,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player
        || input != player
        || CounterKind::from_runtime_tag(*kind_value) != Some(CounterKind::Energy)
        || inputs.as_slice() != [*target, *kind, *amount]
        || *value <= 0
    {
        return Err(invalid());
    }
    let count = usize::try_from(*value).map_err(|_| invalid())?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, you get ");
    output.text("{E}".repeat(count));
    output.text(".");
    Ok(output.finish())
}
