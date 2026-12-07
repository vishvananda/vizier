use vizier_rules::{IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ValueType};

use super::{AbilitySource, RulesTextErrorKind, RulesTextToken, fragments::TokenBuilder};
use crate::{AbilityDefinition, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("subgame player-set aftermath");
    let stage = ability.resolution_subgame.ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [players] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum,
            authority,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if players.value_type != ValueType::PlayerSet
        || collection != players
        || item.value_type != ValueType::Player
        || *maximum != MAXIMUM_BOUNDED_ITEMS
        || *authority != IterationAuthority::FiniteCollection
    {
        return Err(invalid());
    }
    let fraction = crate::decode_life_fraction(operations, *item).ok_or_else(invalid)?;
    let phrase =
        crate::life_fraction_phrase(fraction.divisor, fraction.rounding).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text(crate::subgame_opening_text(stage.decks));
    output.text(" ");
    output.text(crate::subgame_result_subject(stage.result_players));
    output.text(" loses ");
    output.text(phrase);
    output.text(".");
    Ok(output.finish())
}
