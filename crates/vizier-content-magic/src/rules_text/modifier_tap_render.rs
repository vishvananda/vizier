use vizier_rules::{ActionKind, DurationKind, IterationAuthority, Operation, ValueType};

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, RulesTextErrorKind};

use super::action_render::{
    decode_combined_pump_keyword, decode_pump, render_combined_pump_keyword, render_pump,
};
use super::continuous_render::render_grant_keyword;
use super::fragments::{TokenBuilder, append_power_toughness_modifier, effect_recipient};
use super::misc_render::resolution_program;
use super::token::{RulesTextToken, TermCase};

pub(super) fn target(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    target_with_noun(catalog, source, ability, "it")
}

pub(super) fn that_creature(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    target_with_noun(catalog, source, ability, "that creature")
}

fn target_with_noun(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
    noun: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        ..,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        },
        Operation::ConstBool { out: state, value },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Spell
        || ability.targets.len() != 1
        || inputs.as_slice() != [*target, *state]
    {
        return Err(invalid());
    }
    let mut tokens = render_combined_pump_keyword(catalog, source, ability)
        .or_else(|_| render_pump(catalog, source, ability))
        .or_else(|_| render_grant_keyword(catalog, source, ability))?;
    let verb = if *value { "Tap" } else { "Untap" };
    tokens.push(RulesTextToken::Text(format!(" {verb} {noun}.")));
    Ok(tokens)
}

pub(super) fn untap_then_modifier(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstBool {
            out: state,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        ..,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Spell
        || ability.targets.len() != 1
        || inputs.as_slice() != [*target, *state]
    {
        return Err(invalid());
    }
    let (power, toughness, keyword) =
        if let Ok((power, toughness, keyword)) = decode_combined_pump_keyword(catalog, ability) {
            (power, toughness, Some(keyword))
        } else {
            let pump = decode_pump(catalog, ability)?;
            if pump.duration != DurationKind::UntilEndOfTurn {
                return Err(invalid());
            }
            (pump.power, pump.toughness, None)
        };
    let mut output = TokenBuilder::default();
    output.text("Untap ");
    output.extend(effect_recipient(catalog, source, ability, false)?);
    output.text(". It gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    if let Some(keyword) = keyword {
        output.text(" and gains ");
        output.token(RulesTextToken::Keyword(
            super::modal_render::keyword_id(catalog, keyword)?,
            TermCase::Lowercase,
        ));
    }
    output.text(" until end of turn.");
    Ok(output.finish())
}

pub(super) fn controlled(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    controlled_with_noun(catalog, source, ability, "them")
}

pub(super) fn those_creatures(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    controlled_with_noun(catalog, source, ability, "those creatures")
}

fn controlled_with_noun(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
    noun: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let [
        ..,
        Operation::ForEach {
            collection: modified,
            maximum: modified_bound,
            ..
        },
        Operation::ConstBool {
            out: state,
            value: false,
        },
        Operation::ForEach {
            collection,
            item,
            maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Spell
        || !ability.targets.is_empty()
        || collection != modified
        || collection.value_type != ValueType::ObjectSet
        || maximum != modified_bound
        || item != object
        || inputs.as_slice() != [*target, *state]
    {
        return Err(invalid());
    }
    let mut primary = program.clone();
    primary.operations.truncate(program.operations.len() - 3);
    primary.operations.push(Operation::Return);
    let mut tokens = super::action_render::render_object_set_pump_program(
        catalog, source, ability, &primary, false,
    )?;
    tokens.push(RulesTextToken::Text(format!(" Untap {noun}.")));
    Ok(tokens)
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("modifier followed by tap of the same recipient")
}
