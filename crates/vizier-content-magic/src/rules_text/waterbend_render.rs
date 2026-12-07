//! Waterbend rendering reads only typed resolution operands.
use super::decode::ProgramDecoder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use std::fmt::Write;
use vizier_rules::{ActionKind, Operation, ProposalKind};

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
            "waterbend resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let cost = decoder.action_integer(ActionKind::WaterbendOrDiscard, 1)?;
    let count = decoder.action_integer(ActionKind::WaterbendOrDiscard, 2)?;
    let mut text = String::new();
    if program.operations.iter().any(|op| {
        matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )
    }) {
        let inputs = decoder.unique_proposal(ProposalKind::Draw)?;
        let draw = decoder.integer(inputs[1])?;
        write!(
            text,
            "Draw {} {}. Then discard ",
            cardinal(draw),
            if draw == 1 { "card" } else { "cards" }
        )
        .expect("string formatting");
    } else {
        text.push_str("Discard ");
    }
    write!(
        text,
        "{} {} unless you waterbend ",
        if count == 1 {
            "a".to_owned()
        } else {
            cardinal(count)
        },
        if count == 1 { "card" } else { "cards" }
    )
    .expect("string formatting");
    Ok(vec![
        RulesTextToken::Text(text),
        RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(u32::try_from(cost).map_err(
            |_| RulesTextErrorKind::InvalidProgramShape("nonnegative waterbend cost"),
        )?)),
        RulesTextToken::Text(".".to_owned()),
    ])
}
fn cardinal(number: i64) -> String {
    match number {
        1 => "a".to_owned(),
        2 => "two".to_owned(),
        3 => "three".to_owned(),
        4 => "four".to_owned(),
        5 => "five".to_owned(),
        6 => "six".to_owned(),
        7 => "seven".to_owned(),
        _ => number.to_string(),
    }
}
