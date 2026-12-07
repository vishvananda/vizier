//! Bargain words are derived from the typed cast-history condition and ordinary effect.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerConditionDefinition};

pub(super) fn entry(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("bargained source entry");
    let mut ordinary = ability.clone();
    let trigger = ordinary.trigger.as_mut().ok_or_else(invalid)?;
    if trigger.intervening_condition != Some(TriggerConditionDefinition::SourceWasBargained) {
        return Err(invalid());
    }
    trigger.intervening_condition = None;
    let mut tokens = super::entry_spell_return_render::render(catalog, source, &ordinary)
        .or_else(|_| super::trigger_entry_effect_render::render(catalog, source, &ordinary))?;
    let prefix = tokens
        .iter_mut()
        .find_map(|token| match token {
            RulesTextToken::Text(text) if text.contains(", ") => Some(text),
            _ => None,
        })
        .ok_or_else(invalid)?;
    *prefix = prefix.replacen(", ", ", if it was bargained, ", 1);
    Ok(tokens)
}

pub(super) fn cost_reduction(generic: u32) -> Vec<RulesTextToken> {
    vec![
        RulesTextToken::Text("This spell costs ".to_owned()),
        RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(generic)),
        RulesTextToken::Text(" less to cast if it's bargained.".to_owned()),
    ]
}
