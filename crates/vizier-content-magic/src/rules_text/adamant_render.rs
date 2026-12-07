//! Source-blind rendering of actual colored casting-payment conditions.
use super::{
    decode::ProgramDecoder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ManaColor, NumberExpr, StaticOperation,
    TriggerConditionDefinition,
};
use vizier_rules::Operation;

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("colored casting payment guard")
}

fn condition(color: Option<ManaColor>, minimum: u32, subject: &str) -> String {
    let color = match color {
        None => "of the same color",
        Some(ManaColor::White) => "white",
        Some(ManaColor::Blue) => "blue",
        Some(ManaColor::Black) => "black",
        Some(ManaColor::Red) => "red",
        Some(ManaColor::Green) => "green",
        Some(ManaColor::Colorless) => "colorless",
    };
    let minimum = if minimum == 3 {
        "three".to_owned()
    } else {
        minimum.to_string()
    };
    if color == "of the same color" {
        format!("if at least {minimum} mana {color} was spent to cast {subject}, ")
    } else {
        format!("if at least {minimum} {color} mana was spent to cast {subject}, ")
    }
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let word = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id
        .starts_with("adamant.");
    if let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        && program.operations.len() > 6
    {
        let split = program.operations.len() - 6;
        if let Some(guard) = crate::static_program::adamant::guard(&program.operations[split..]) {
            let mut draw = program.clone();
            draw.operations = program.operations[..split].to_vec();
            draw.operations.push(Operation::Return);
            let decoder = ProgramDecoder::new(&draw)?;
            let [_, count] = decoder.proposal(vizier_rules::ProposalKind::Draw)? else {
                return Err(invalid());
            };
            let NumberExpr::Constant(count) = decoder.number(*count)? else {
                return Err(invalid());
            };
            let mut tokens = if count == 1 {
                vec![RulesTextToken::Text("Draw a card.\n".to_owned())]
            } else {
                vec![
                    RulesTextToken::Text("Draw ".to_owned()),
                    RulesTextToken::Number(super::token::NumberToken {
                        expression: NumberExpr::Constant(count),
                        style: super::token::NumberStyle::Word,
                    }),
                    RulesTextToken::Text(" cards.\n".to_owned()),
                ]
            };
            tokens.extend(render_scry(program, &guard, word)?);
            return Ok(tokens);
        }
    }
    let mut tokens = if let Some(trigger) = &ability.trigger {
        let Some(TriggerConditionDefinition::SourceManaSpentAtLeast { color, minimum }) =
            trigger.intervening_condition
        else {
            return Err(invalid());
        };
        let mut ordinary = ability.clone();
        ordinary
            .trigger
            .as_mut()
            .ok_or_else(invalid)?
            .intervening_condition = None;
        let mut tokens = super::trigger_render::render_simple_trigger(catalog, face, &ordinary)?;
        let comma = tokens
            .iter_mut()
            .find_map(|token| match token {
                RulesTextToken::Text(text) if text.contains(", ") => Some(text),
                _ => None,
            })
            .ok_or_else(invalid)?;
        *comma = comma.replacen(", ", &format!(", {}", condition(color, minimum, "it")), 1);
        tokens
    } else if let Some(id) = ability.programs.replacement {
        let program = catalog.program(id).ok_or_else(invalid)?;
        let StaticOperation::EntersWithManaSpentCounters {
            counter,
            count,
            color,
            minimum,
        } = crate::decode_static_operation(program).map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        let mut tokens = super::static_render::render_entry_counters(
            catalog,
            face,
            counter,
            &NumberExpr::Constant(i64::from(count)),
        );
        lowercase(&mut tokens)?;
        let mut prefix = condition(color, minimum, "this spell");
        prefix
            .get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_uppercase();
        tokens.insert(0, RulesTextToken::Text(prefix));
        tokens
    } else {
        let program = super::misc_render::resolution_program(catalog, ability)?;
        let guard =
            crate::static_program::adamant::guard(&program.operations).ok_or_else(invalid)?;
        render_scry(program, &guard, false)?
    };
    if word {
        tokens.insert(0, RulesTextToken::Text("Adamant — ".to_owned()));
    }
    Ok(tokens)
}

fn lowercase(tokens: &mut [RulesTextToken]) -> Result<(), RulesTextErrorKind> {
    let Some(RulesTextToken::Text(text)) = tokens.first_mut() else {
        return Err(invalid());
    };
    text.get_mut(..1)
        .ok_or_else(invalid)?
        .make_ascii_lowercase();
    Ok(())
}

fn render_scry(
    program: &vizier_rules::Program,
    guard: &crate::static_program::adamant::Guard<'_>,
    word: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut inner = program.clone();
    inner.operations = guard.effect.to_vec();
    inner.operations.push(Operation::Return);
    let decoder = ProgramDecoder::new(&inner)?;
    let count = decoder.scry_count(false)?;
    let mut prefix = condition(guard.color, guard.minimum, "this spell");
    prefix
        .get_mut(..1)
        .ok_or_else(invalid)?
        .make_ascii_uppercase();
    Ok(vec![RulesTextToken::Text(format!(
        "{}{prefix}scry {count}.",
        if word { "Adamant — " } else { "" }
    ))])
}
