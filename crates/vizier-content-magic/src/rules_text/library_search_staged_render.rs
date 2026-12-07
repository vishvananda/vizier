use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_reference(catalog, face, ability, "it")
}

pub(super) fn render_that_card(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_reference(catalog, face, ability, "that card")
}

fn render_with_reference(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reference: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("staged basic-land search");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstBool { out, value },
        Operation::ApplyAction {
            kind: ActionKind::SearchBasicLandToBattlefield,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            inputs: shuffle,
            continuation_slot: None,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player
        || out.value_type != ValueType::Bool
        || inputs.as_slice() != [*player, *out]
        || shuffle.as_slice() != [*player]
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(format!(
        "Search your library for a basic land card, put {reference} onto the battlefield{}, then shuffle.",
        if *value { " tapped" } else { "" }
    ))])
}
