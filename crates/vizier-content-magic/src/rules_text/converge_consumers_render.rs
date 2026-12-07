//! Decode the payment binding before rendering its ordinary consumer.
use super::{
    decode::ProgramDecoder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, NumberVariable};
use vizier_rules::{Operation, QueryKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("payment-color consumer");
    let mechanic = &catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id;
    let (labelled, consumer) = mechanic
        .strip_prefix("converge.")
        .map(|s| (true, s))
        .or_else(|| {
            mechanic
                .strip_prefix("mana.colors_spent.")
                .map(|s| (false, s))
        })
        .ok_or_else(invalid)?;
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let mut decoded = catalog.clone();
    let program = &mut decoded.programs[id.index() as usize];
    let mut queries = program.operations.iter_mut().filter(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::SpellManaColorsSpent,
                ..
            }
        )
    });
    let query = queries.next().ok_or_else(invalid)?;
    let Operation::Query { out, inputs, .. } = query else {
        unreachable!();
    };
    if !inputs.is_empty() {
        return Err(invalid());
    }
    *query = Operation::ConstInt {
        out: *out,
        value: 1,
    };
    if queries.next().is_some() {
        return Err(invalid());
    }
    let mut tokens = match consumer {
        "draw" => super::numeric_render::render_draw(&decoded, face, ability, false)?,
        "draw_discard" => {
            ProgramDecoder::new(decoded.program(id).ok_or_else(invalid)?)?
                .draw_then_discard_chosen()?;
            super::numeric_render::render_draw_then_discard_chosen(&decoded, face, ability)?
        }
        "damage" => super::numeric_render::render_mass_damage(&decoded, face, ability)?,
        "counters" => render_counters(&decoded, face, ability)?,
        _ => return Err(invalid()),
    };
    if consumer == "damage" || consumer == "counters" {
        let token = tokens
            .iter_mut()
            .find_map(|token| match token {
                RulesTextToken::Number(number) => Some(number),
                _ => None,
            })
            .ok_or_else(invalid)?;
        if token.expression != NumberExpr::Constant(1) {
            return Err(invalid());
        }
        token.expression = NumberExpr::Variable(NumberVariable::ChosenX);
        if consumer == "damage" {
            let Some(RulesTextToken::Text(last)) = tokens.last_mut() else {
                return Err(invalid());
            };
            *last = last.trim_end_matches('.').to_owned()
                + ", where X is the number of colors of mana spent to cast this spell.";
        }
    } else {
        // The ordinary decoder validated the action and both fixed operands.
        let Some(RulesTextToken::Text(first)) = tokens.first_mut() else {
            return Err(invalid());
        };
        *first = first.replacen(
            "Draw a card",
            "Draw X cards, where X is the number of colors of mana spent to cast this spell",
            1,
        );
        for token in &mut tokens {
            if let RulesTextToken::Text(text) = token {
                *text = text.replace(", then discard", ". Then discard");
            }
        }
    }
    if labelled {
        tokens.insert(0, RulesTextToken::Text("Converge — ".to_owned()));
    }
    Ok(tokens)
}

fn render_counters(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("payment-color counter consumer");
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(catalog.program(id).ok_or_else(invalid)?)?;
    let counter = decoder.counter_change()?;
    if counter.amount != Some(NumberExpr::Constant(1)) {
        return Err(invalid());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let mut output = super::fragments::TokenBuilder::default();
    output.text("Put ");
    output.token(RulesTextToken::Number(super::token::NumberToken {
        expression: NumberExpr::Constant(1),
        style: super::token::NumberStyle::Digits,
    }));
    output.text(" ");
    output.token(RulesTextToken::Counter(counter.counter));
    output.text("s on target ");
    output.extend(super::fragments::target_phrase(catalog, target)?);
    output.text(", where X is the number of colors of mana spent to cast this spell.");
    if !ability.programs.continuous.is_empty() {
        let mut grant = super::continuous_render::render_grant_keyword(catalog, face, ability)?;
        if let Some(RulesTextToken::Text(text)) = grant.first_mut() {
            *text = text.replacen("Target ", "That ", 1);
        }
        output.text(" ");
        output.extend(grant);
    }
    Ok(output.finish())
}
