//! "If it would leave the battlefield, exile it instead of putting it
//! anywhere else": the replacement that a resolution creates for one permanent
//! that it moved (rules 614.1a, 614.6 and 400.7).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::ActionKind;

use super::super::bindings::Scope;
use super::super::{body, operation, result_objects};

/// Lower the replacement, or say that it is not this one. The permanent is the
/// one that an earlier instruction moved, so the effect is empty when that
/// move did not happen.
pub(super) fn created(
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> bool {
    let ir::ReplacementEvent::Object {
        event: ir::ReplacedObjectEvent::LeavesBattlefield,
        objects: ir::ObjectFilter::SameObject(object),
    } = event
    else {
        return false;
    };
    let ir::ObjectRef::Result { result: moved, .. } = object else {
        return false;
    };
    let ir::Duration::WhileOnBattlefield(ir::ObjectRef::Result {
        result: watched,
        index: 0,
        phase: ir::ObjectPhase::After,
    }) = duration
    else {
        return false;
    };
    if watched.0 != moved.0
        || !matches!(limit, ir::ReplacementLimit::UntilExpired)
        || !body::departure_exile_fact(body)
    {
        return false;
    }
    let Some(permanent) = result_objects::one(scope, object) else {
        return false;
    };
    operation::apply(
        scope,
        ActionKind::CreateDepartureExileReplacement,
        vec![permanent],
        1,
    );
    true
}
