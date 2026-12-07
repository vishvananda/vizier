//! Decode the compound Magic reveal/entry instruction from bounded typed operands.
use super::{
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, RegionKind, ValueType};
pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("reveal creature entry instruction");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(player),
        },
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: look,
            value: count,
        },
        Operation::ConstInt {
            out: amount,
            value: counters,
        },
        Operation::ApplyAction {
            kind: ActionKind::RevealCreatureWithCountersAndHexproof,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player
        || program.parameters.as_slice() != [*player]
        || inputs.as_slice() != [*player, *library, *battlefield, *look, *amount]
        || !ability.targets.is_empty()
        || !program.captures.is_empty()
        || *count <= 0
        || *count > i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || *counters < 0
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text(format!("Reveal the top {} cards of your library. Put a creature card from among them onto the battlefield with {} +1/+1 counters on it. It gains hexproof until your next turn. Then shuffle.", word(*count),word(*counters)));
    Ok(output.finish())
}
fn word(number: i64) -> String {
    match number {
        0 => "zero".into(),
        1 => "one".into(),
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        5 => "five".into(),
        6 => "six".into(),
        7 => "seven".into(),
        8 => "eight".into(),
        9 => "nine".into(),
        10 => "ten".into(),
        _ => number.to_string(),
    }
}
