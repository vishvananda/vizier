//! Turn a permanent face down in place using the specified characteristics (rule 708.2a).

use oracle_ir_grammar::model::ir;
use vizier_rules::ActionKind;

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering};
use super::super::{keyword_action, movement};
use super::{apply, engine_gap};

pub(super) fn turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
    as_creature: &ir::FaceDownAs,
) -> Lowered<()> {
    let ir::ObjectSet::One(object) = objects else {
        return Err(engine_gap(lowering, operation, "face-down turn of a set"));
    };
    let profile = movement::face_down::creature_profile(as_creature)
        .ok_or_else(|| engine_gap(lowering, operation, "unknown face-down creature profile"))?;
    let target = keyword_action::permanent_operand(lowering, scope, object, "face-down object")?;
    let profile = scope.emitter.constant(profile.tag());
    apply(scope, ActionKind::TurnFaceDown, vec![target, profile], 1);
    Ok(())
}
