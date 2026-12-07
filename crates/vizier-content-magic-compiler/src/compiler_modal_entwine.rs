//! Entwine modifies the existing spell mode choice, never the mode effects.
use crate::{AbilityAst, ability_spec::EntwineCostSpec};

#[cfg(test)]
#[path = "compiler_modal_entwine_tests.rs"]
pub(crate) mod tests;

pub(crate) fn apply(
    mut ast: AbilityAst,
    cost: EntwineCostSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(spell) = &mut ast else {
        return None;
    };
    let choice = spell.mode_choice.as_mut()?;
    // Entwine replaces the printed cardinality with all modes, not an
    // arbitrary intermediate number of modes (CR 702.42a).
    if choice.minimum != choice.maximum || usize::from(choice.maximum) >= choice.modes.len() {
        return None;
    }
    choice.maximum = u16::try_from(choice.modes.len()).ok()?;
    choice.extension.entwine = Some(cost);
    Some((ast, "modal.entwine", "modal.entwine"))
}
