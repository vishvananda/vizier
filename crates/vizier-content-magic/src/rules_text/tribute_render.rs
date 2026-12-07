//! Tribute words are derived from the typed cast-history condition and ordinary effect.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerConditionDefinition};

pub(super) fn entry(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("unpaid tribute source entry");
    let mut ordinary = ability.clone();
    let trigger = ordinary.trigger.as_mut().ok_or_else(invalid)?;
    if trigger.intervening_condition != Some(TriggerConditionDefinition::SourceTributeNotPaid) {
        return Err(invalid());
    }
    trigger.intervening_condition = None;
    let mut tokens = super::trigger_entry_effect_render::render(catalog, source, &ordinary)?;
    let prefix = tokens
        .iter_mut()
        .find_map(|token| match token {
            RulesTextToken::Text(text) if text.contains(", ") => Some(text),
            _ => None,
        })
        .ok_or_else(invalid)?;
    *prefix = prefix.replacen(", ", ", if tribute wasn't paid, ", 1);
    Ok(tokens)
}
