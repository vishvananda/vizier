//! Raid's words are derived from the player's history query and typed effect.

use super::{
    decode::ProgramDecoder,
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, ManaSymbol};
use vizier_rules::{Operation, ProgramKind, QueryKind, ValueType};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("raid controller attack history")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let condition = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [controller] = condition.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: attacked,
            kind: QueryKind::PlayerAttackedThisTurn,
            inputs,
        },
        Operation::If {
            condition: tested,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = condition.operations.as_slice()
    else {
        return Err(invalid());
    };
    if condition.kind != ProgramKind::TriggerCondition
        || controller.value_type != ValueType::Player
        || inputs.as_slice() != [*controller]
        || attacked != tested
        || !then_operations.is_empty()
        || !matches!(else_operations.as_slice(), [Operation::Fail { .. }])
        || trigger.intervening_condition.is_some()
    {
        return Err(invalid());
    }
    let mut ordinary = ability.clone();
    ordinary
        .trigger
        .as_mut()
        .ok_or_else(invalid)?
        .condition_program = None;
    let mut tokens = mana_or_simple_trigger_tokens(catalog, face, &ordinary)?;
    let comma = tokens
        .iter_mut()
        .find_map(|token| match token {
            RulesTextToken::Text(text) if text.contains(", ") => Some(text),
            _ => None,
        })
        .ok_or_else(invalid)?;
    *comma = comma.replacen(", ", ", if you attacked this turn, ", 1);
    tokens.insert(0, RulesTextToken::Text("Raid — ".to_owned()));
    Ok(tokens)
}

pub(super) fn cost_reduction(generic: u32) -> Vec<RulesTextToken> {
    vec![
        RulesTextToken::Text("Raid — This spell costs ".to_owned()),
        RulesTextToken::ManaSymbol(ManaSymbol::Generic(generic)),
        RulesTextToken::Text(" less to cast if you attacked this turn.".to_owned()),
    ]
}

pub(super) fn mana_trigger_tokens(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    mana_or_simple_trigger_tokens(catalog, face, ability)
}
fn mana_or_simple_trigger_tokens(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let tokens = if let Ok(mana) = ProgramDecoder::new(program)?.added_mana() {
        let mut output = TokenBuilder::default();
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            ability.trigger.as_ref().ok_or_else(invalid)?,
        )?;
        output.text(", add ");
        for addition in mana {
            let kind = addition.kind.ok_or_else(invalid)?;
            if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&addition.amount) {
                return Err(invalid());
            }
            for _ in 0..addition.amount {
                output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
            }
        }
        output.text(".");
        output.finish()
    } else {
        super::trigger_render::render_simple_trigger(catalog, face, ability)?
    };
    Ok(tokens)
}
