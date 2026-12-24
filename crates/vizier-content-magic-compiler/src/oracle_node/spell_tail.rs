//! Rule 608.2c. The paragraphs of a spell are followed in the order written.
//! The grammar reads a paragraph after a list of modes as a second spell
//! ability, and the engine resolves one spell ability of a face. The two are
//! one spell here: each mode ends with the instructions of the paragraph.
//!
//! The work is one copy of the paragraph for each mode.
use oracle_ir_grammar::model::ir;

/// The one spell that a list of modes and the paragraph after it form. Only
/// for a list of which one mode is chosen: with more, the paragraph would
/// resolve once for each. A paragraph with its own targets or modes is not
/// joined.
pub(crate) fn join(modal: &ir::Ability, tail: &ir::Ability) -> Option<ir::Ability> {
    let ir::Ability::Spell { announcement, body } = meaning(tail) else {
        return None;
    };
    if announcement.modes.is_some() || !announcement.targets.is_empty() {
        return None;
    }
    let mut joined = modal.clone();
    let selection = modes_mut(&mut joined)?;
    if !matches!(selection.count.minimum, ir::Expr::Constant(1))
        || !matches!(selection.count.maximum, ir::Expr::Constant(1))
        || selection.rules.surcharge.is_some()
    {
        return None;
    }
    for option in &mut selection.options {
        option
            .body
            .instructions
            .extend(body.instructions.iter().cloned());
    }
    Some(joined)
}

/// The ability under its labels and reminder text.
fn meaning(ability: &ir::Ability) -> &ir::Ability {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        meaning(ability)
    } else {
        ability
    }
}

/// The modes of a spell that has no target or instruction outside them.
fn modes_mut(ability: &mut ir::Ability) -> Option<&mut ir::ModeSelection> {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return modes_mut(ability);
    }
    if let ir::Ability::Spell { announcement, body } = ability
        && announcement.targets.is_empty()
        && body.instructions.is_empty()
    {
        announcement.modes.as_deref_mut()
    } else {
        None
    }
}
