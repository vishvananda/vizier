use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, MagicState, ObjectId,
    PermanentSetPredicate, color_values, for_each_selected_permanent,
};

pub(super) fn at_least(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    predicate: &PermanentSetPredicate,
    minimum: u32,
) -> Result<bool, CharacteristicError> {
    if minimum == 0 {
        return Ok(true);
    }
    let colors = match predicate.color {
        Some(value) => {
            let Some(colors) = color_values(state, source, value) else {
                return Ok(false);
            };
            Some(colors)
        }
        None => None,
    };
    let mut count = 0_u32;
    for_each_selected_permanent(state, catalog, rules, source, predicate, |_, current| {
        if colors.is_none_or(|colors| {
            colors
                .into_iter()
                .any(|color| current.colors.contains(color))
        }) {
            count += 1;
        }
        Ok(count < minimum)
    })?;
    Ok(count >= minimum)
}
