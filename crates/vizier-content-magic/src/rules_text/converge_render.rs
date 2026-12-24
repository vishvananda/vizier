//! Render payment-color counts from their typed query and consuming operation.
use super::{
    decode::ProgramDecoder,
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, StaticOperation};
use vizier_rules::{ActionKind, Operation, QueryKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_ability_word(catalog, face, ability, true)
}

pub(super) fn render_without_ability_word(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_ability_word(catalog, face, ability, false)
}

fn render_with_ability_word(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    has_ability_word: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("mana colors spent");
    if let Some(id) = ability.programs.replacement {
        if ability.programs.condition.is_some() {
            return Err(invalid());
        }
        let program = catalog.program(id).ok_or_else(invalid)?;
        let StaticOperation::EntersWithManaColorsCounters { counter } =
            crate::decode_static_operation(program).map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        let mut tokens = super::static_render::render_entry_counters(
            catalog,
            face,
            counter,
            &NumberExpr::Constant(1),
        );
        append_suffix(&mut tokens, " for each color of mana spent to cast it.")?;
        if has_ability_word {
            tokens.insert(0, RulesTextToken::Text("Converge — ".to_owned()));
        }
        return Ok(tokens);
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let mut ordinary = program.clone();
    let Some(query) = ordinary.operations.iter_mut().find(|op| {
        matches!(
            op,
            Operation::Query {
                kind: QueryKind::SpellManaColorsSpent,
                ..
            }
        )
    }) else {
        return Err(invalid());
    };
    let Operation::Query {
        out: count, inputs, ..
    } = query
    else {
        unreachable!();
    };
    if !inputs.is_empty() {
        return Err(invalid());
    }
    let count = *count;
    *query = Operation::ConstInt {
        out: count,
        value: 1,
    };
    if let Ok(crate::ResolutionNumberExpression::Constant(1)) =
        ProgramDecoder::new(&ordinary)?.create_token_count()
    {
        let [id] = ability.token_definitions.as_slice() else {
            return Err(invalid());
        };
        let token = catalog.token(*id).ok_or_else(invalid)?;
        let mut output = TokenBuilder::default();
        if has_ability_word {
            output.text("Converge — ");
        }
        super::misc_render::append_token_creation(
            &mut output,
            catalog,
            face,
            super::misc_render::TokenQuantity::Fixed(1),
            token,
            true,
            true,
        )?;
        output.text(" for each color of mana spent to cast this spell.");
        return Ok(output.finish());
    }
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstInt { out, value: 1 },
        Operation::ApplyAction {
            kind: ActionKind::TargetHandDiscardByChooser,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        Operation::Return,
    ] = ordinary.operations.as_slice()
    else {
        return Err(invalid());
    };
    if *out != count
        || inputs.as_slice() != [*target, *target, count]
        || ordinary.parameters.as_slice() != [*target]
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if has_ability_word {
        output.text("Converge — ");
    }
    output.text("Target player discards X cards, where X is the number of colors of mana spent to cast this spell.");
    Ok(output.finish())
}

fn append_suffix(tokens: &mut [RulesTextToken], suffix: &str) -> Result<(), RulesTextErrorKind> {
    let Some(RulesTextToken::Text(text)) = tokens.last_mut() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "entry counter sentence",
        ));
    };
    *text = text.trim_end_matches('.').to_owned() + suffix;
    Ok(())
}
