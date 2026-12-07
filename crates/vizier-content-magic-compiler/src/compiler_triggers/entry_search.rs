//! Source-entry recruitment composes the canonical search and trigger owners.
use crate::{AbilityAst, EffectPrimitive, EffectSpec};

pub(crate) fn optional_basic_land_to_hand(
    mut spell: crate::SpellEffectSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let [EffectSpec::Primitive(EffectPrimitive::SearchRegion { plan, optional, .. })] =
        spell.effects.as_mut_slice()
    else {
        return None;
    };
    let crate::LibrarySearchPlan::Fixed { owner, count } = plan else {
        return None;
    };
    let choice = spell.resolution_object_choice.take()?;
    (*count == choice.maximum).then_some(())?;
    *plan = crate::LibrarySearchPlan::Selected {
        owner: *owner,
        choice,
    };
    *optional = true;
    Some((
        super::source_entry_trigger_ast(None, None, spell.effects),
        "trigger.source_enters_optional_basic_land_search",
        "trigger.source_enters_optional_basic_land_search",
    ))
}

#[cfg(test)]
pub(crate) mod tests;
