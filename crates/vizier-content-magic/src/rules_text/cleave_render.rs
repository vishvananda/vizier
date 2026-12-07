//! Recover bracket notation from the two typed casting forms, without Oracle
//! source text. Cleave only deletes words; neither form is a runtime text edit.
use super::{RulesTextBlock, RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::AbilityDefinition;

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
    let text = brackets(&normal.plain_text(catalog)?, &cleaved.plain_text(catalog)?)?;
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
    block.tokens.push(RulesTextToken::Text(format!("\n{text}")));
    Ok(block)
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
