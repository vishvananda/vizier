//! Recover bracket notation from the two typed casting forms, without Oracle
//! source text. Cleave only deletes words; neither form is a runtime text edit.
use super::decode::ProgramDecoder;
use super::token::{NumberStyle, NumberToken};
use super::{RulesTextBlock, RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::{AbilityDefinition, NumberExpr, NumberQuery, NumberVariable};

pub(super) fn block(
    renderer: &RulesTextRenderer<'_>,
    catalog: &crate::DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let choice = ability.mode_choice.as_ref().ok_or(invalid())?;
    let cost = choice
        .cleave
        .as_ref()
        .and_then(|cleave| catalog.cost(cleave.mana_cost))
        .ok_or(invalid())?;
    let mut forms = Vec::new();
    for (index, mode) in choice.modes.iter().enumerate() {
        let mut single = ability.clone();
        single.mode_choice = None;
        if index == 1 {
            single.mechanic = choice.cleave.as_ref().ok_or(invalid())?.mechanic;
        }
        single.targets.clone_from(&mode.targets);
        single.programs.resolution = Some(mode.program);
        single
            .programs
            .continuous
            .clone_from(&mode.continuous_programs);
        single.token_definitions.clone_from(&mode.token_definitions);
        forms.push(renderer.render_ability(&single)?);
    }
    let [normal, cleaved] = forms.as_slice() else {
        return Err(invalid());
    };
    let defined_x = defined_x_tokens(catalog, choice, cost, normal, cleaved);
    let mut block = RulesTextBlock {
        source: normal.source.clone(),
        tokens: Vec::new(),
    };
    block
        .tokens
        .push(RulesTextToken::Text("Cleave ".to_owned()));
    block
        .tokens
        .extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    block.tokens.push(RulesTextToken::Text("\n".to_owned()));
    if let Some(tokens) = defined_x {
        block.tokens.extend(tokens);
    } else {
        let text = brackets(&normal.plain_text(catalog)?, &cleaved.plain_text(catalog)?)?;
        block.tokens.push(RulesTextToken::Text(text));
    }
    Ok(block)
}

// A definition can only be introduced when both operands in the normal form
// are the same count and both in the paid form are the announced X. Compare
// typed rendered atoms after substituting that one expression, so source,
// wording, target, and every other atom must still agree.
fn defined_x_tokens(
    catalog: &crate::DefinitionCatalog,
    choice: &crate::ModeChoiceDefinition,
    cost: &crate::ManaCostExpr,
    normal: &RulesTextBlock,
    paid: &RulesTextBlock,
) -> Option<Vec<RulesTextToken>> {
    let [normal_mode, paid_mode] = choice.modes.as_slice() else {
        return None;
    };
    if cost
        .symbols
        .iter()
        .filter(|symbol| **symbol == crate::ManaSymbol::Variable)
        .count()
        != 1
        || normal_mode.targets != paid_mode.targets
        || !normal_mode.continuous_programs.is_empty()
        || !paid_mode.continuous_programs.is_empty()
        || !normal_mode.token_definitions.is_empty()
        || !paid_mode.token_definitions.is_empty()
        || normal_mode.resolution_object_choice.is_some()
        || paid_mode.resolution_object_choice.is_some()
        || normal.source != paid.source
    {
        return None;
    }
    let normal_program = catalog.program(normal_mode.program)?;
    let paid_program = catalog.program(paid_mode.program)?;
    let normal_amount = ProgramDecoder::new(normal_program)
        .ok()?
        .paired_damage_and_life()
        .ok()?;
    let paid_amount = ProgramDecoder::new(paid_program)
        .ok()?
        .paired_damage_and_life()
        .ok()?;
    defined_x_from_atoms(&normal_amount, &paid_amount, &normal.tokens, &paid.tokens)
}

fn defined_x_from_atoms(
    normal_amount: &NumberExpr,
    paid_amount: &NumberExpr,
    normal: &[RulesTextToken],
    paid: &[RulesTextToken],
) -> Option<Vec<RulesTextToken>> {
    let count = NumberExpr::Extension(NumberQuery::ControlledCreatureCount);
    let x = NumberExpr::Variable(NumberVariable::ChosenX);
    if normal_amount != &count || paid_amount != &x {
        return None;
    }
    let mut normalized = normal.to_vec();
    let mut replacements = 0;
    for token in &mut normalized {
        if let RulesTextToken::Number(number) = token
            && number.expression == count
        {
            number.expression = x.clone();
            replacements += 1;
        }
    }
    if replacements != 2 || normalized != paid {
        return None;
    }
    let mut result = paid.to_vec();
    result.push(RulesTextToken::Text(" [X is ".to_owned()));
    result.push(RulesTextToken::Number(NumberToken {
        expression: count,
        style: NumberStyle::Digits,
    }));
    result.push(RulesTextToken::Text(".]".to_owned()));
    Some(result)
}

/// Match whole lexical units so a letter inside a removed word cannot stand
/// for a surviving word. Punctuation is independent, allowing bracketed commas.
fn units(text: &str) -> Vec<(usize, usize)> {
    let mut result = Vec::new();
    let mut start = None;
    for (offset, ch) in text.char_indices() {
        if ch.is_alphanumeric() {
            start.get_or_insert(offset);
        } else {
            if let Some(begin) = start.take() {
                result.push((begin, offset));
            }
            if !ch.is_whitespace() {
                result.push((offset, offset + ch.len_utf8()));
            }
        }
    }
    if let Some(begin) = start {
        result.push((begin, text.len()));
    }
    result
}

fn brackets(normal: &str, cleaved: &str) -> Result<String, RulesTextErrorKind> {
    let other = units(cleaved);
    let mut next = 0;
    let mut removed = None;
    let mut cursor = 0;
    let mut result = String::new();
    for (start, end) in units(normal) {
        let kept = other
            .get(next)
            .is_some_and(|(a, b)| normal[start..end].eq_ignore_ascii_case(&cleaved[*a..*b]));
        if kept {
            if let Some((begin, last)) = removed.take() {
                result.push_str(&normal[cursor..begin]);
                result.push('[');
                result.push_str(&normal[begin..last]);
                result.push(']');
                cursor = last;
            }
            next += 1;
        } else {
            let range = removed.get_or_insert((start, end));
            range.1 = end;
        }
    }
    if next != other.len() {
        return Err(invalid());
    }
    if let Some((begin, last)) = removed {
        result.push_str(&normal[cursor..begin]);
        result.push('[');
        result.push_str(&normal[begin..last]);
        result.push(']');
        cursor = last;
    }
    result.push_str(&normal[cursor..]);
    Ok(result)
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("cleave casting forms")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracket_recovery_keeps_fixed_deletions_and_refuses_replacements() {
        assert_eq!(
            brackets(
                "Destroy target attacking creature.",
                "Destroy target creature."
            )
            .unwrap(),
            "Destroy target [attacking] creature."
        );
        assert!(
            brackets(
                "Destroy target attacking creature.",
                "Destroy target blocking creature."
            )
            .is_err()
        );
        assert!(
            brackets(
                "Destroy target creature.",
                "Destroy target creature or planeswalker."
            )
            .is_err()
        );
    }

    fn amount(expression: NumberExpr) -> RulesTextToken {
        RulesTextToken::Number(NumberToken {
            expression,
            style: NumberStyle::Digits,
        })
    }

    #[test]
    fn defined_x_requires_matching_typed_expressions_and_atoms() {
        let count = NumberExpr::Extension(NumberQuery::ControlledCreatureCount);
        let x = NumberExpr::Variable(NumberVariable::ChosenX);
        let normal = vec![
            RulesTextToken::Text("deals ".into()),
            amount(count.clone()),
            RulesTextToken::Text(" and gains ".into()),
            amount(count.clone()),
            RulesTextToken::Text(" life.".into()),
        ];
        let paid = vec![
            RulesTextToken::Text("deals ".into()),
            amount(x.clone()),
            RulesTextToken::Text(" and gains ".into()),
            amount(x.clone()),
            RulesTextToken::Text(" life.".into()),
        ];
        let render = |n, p, normal: &[RulesTextToken], paid: &[RulesTextToken]| {
            defined_x_from_atoms(&n, &p, normal, paid)
        };
        let ns = count.clone();
        let ps = x.clone();
        let result = render(ns.clone(), ps.clone(), &normal, &paid).unwrap();
        assert_eq!(&result[..paid.len()], paid.as_slice());
        assert_eq!(
            &result[paid.len()..],
            &[
                RulesTextToken::Text(" [X is ".into()),
                amount(count.clone()),
                RulesTextToken::Text(".]".into())
            ]
        );
        assert!(render(NumberExpr::Constant(1), ps.clone(), &normal, &paid).is_none());
        assert!(render(ns.clone(), NumberExpr::Constant(1), &normal, &paid).is_none());
        let mut other = paid.clone();
        other[2] = RulesTextToken::Text(" or gains ".into());
        assert!(render(ns.clone(), ps.clone(), &normal, &other).is_none());
        let mut other = normal.clone();
        other[3] = amount(NumberExpr::Constant(1));
        assert!(render(ns, ps, &other, &paid).is_none());
    }
}
