//! An instruction that phases a permanent in (rule 702.26c).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{held_target, objects};

/// Attachments that phased out with the permanent return with it, so the
/// work bound is the bound of the board.
pub(super) fn one(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::KeywordAction,
    actor: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    let acts = matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    // A phased-out permanent is no target now, but the ability that kept it
    // can still name it.
    let kept = if let ir::ObjectRef::Target { slot, .. } = object
        && acts
    {
        held_target::permanent(scope, slot.0)
    } else {
        None
    };
    let Some(set) = kept.and_then(|kept| objects::singleton(scope, kept)) else {
        return Err(lowering.refuse(
            "KeywordAction",
            action,
            NodeCapability::Engine("phase in of this subject"),
        ));
    };
    super::operation::apply(
        scope,
        ActionKind::PhaseInObjects,
        vec![set],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}
