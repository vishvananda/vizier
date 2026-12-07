use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "controller library search",
        ))?;
    ProgramDecoder::new(program)?;
    let [controller, ability_parameter] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("search controller"));
    };
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(library_owner),
        },
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ConstInt {
            out: count_register,
            value: count,
        },
        Operation::ApplyAction {
            kind: ActionKind::SearchRegion,
            inputs: search_inputs,
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            inputs: shuffle_inputs,
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        ..,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller library exile search",
        ));
    };
    if controller.value_type != ValueType::Player
        || ability_parameter.value_type != ValueType::Ability
        || library_owner != controller
        || search_inputs.as_slice() != [*controller, *controller, *library, *exile, *count_register]
        || shuffle_inputs.as_slice() != [*controller]
        || *count <= 0
        || *count > i64::from(MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller library exile search operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Search your library for ");
    output.token(super::misc_render::number(
        NumberExpr::Constant(*count),
        NumberStyle::Word,
    ));
    output.text(" cards, exile them, then shuffle.");
    Ok(output.finish())
}
