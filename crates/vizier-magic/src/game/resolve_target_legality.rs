//! CR 608.2b applies to the whole spell, even when its typed program
//! selects a target set instead of validating individual target operands.

use crate::game::{MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_content_magic::AbilityDefinition;
use vizier_core::ObjectId;

pub(in crate::game) fn finish_if_all_targets_illegal(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    spell: &crate::state::SpellState,
    ability: &AbilityDefinition,
) -> Option<MagicOutcome> {
    if engine.active_flow().stack.live_resolving() == Some(object) {
        return None;
    }
    if !crate::game::resolution_evaluation::all_spell_targets_illegal(
        engine.rules_query(),
        object,
        spell,
        ability,
    ) {
        return None;
    }
    let owner = engine.owner(object)?;
    let request =
        match crate::game::zone_move::spell_after_stack(engine.rules_query(), object, owner) {
            Ok(request) => request,
            Err(error) => return Some(crate::game::command::faulted(error)),
        };
    // CR 608.2b removes this spell without resolving it. The resolving marker
    // is a rules fact: observers such as haunt must not see it on this path.
    Some(engine.commit_with_state_based_plan(
        meta,
        crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object)),
        crate::game::command::BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..Default::default()
        },
        engine.priority_starter(),
    ))
}
