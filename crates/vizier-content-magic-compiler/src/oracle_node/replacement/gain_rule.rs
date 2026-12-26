//! "If that player would gain life this turn, that player gains no life
//! instead" (rules 119.7 and 614.1a): the rule that those players cannot gain
//! life, for the same turn.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering};

/// Lower the created effect if it is one of this kind.
pub(super) fn created(
    lowering: &mut Lowering,
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::GainLife,
        players,
    } = event
    else {
        return Ok(false);
    };
    if !matches!(limit, ir::ReplacementLimit::UntilExpired)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::ModifyEvent {
                    change: ir::EventChange::Cancel
                },
                ..
            }]
        )
    {
        return Ok(false);
    }
    let prohibition = ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Players(players.clone()),
        changes: vec![ir::Change::PlayerRule(ir::PlayerRule::Prohibit(
            ir::PlayerAction::GainLife,
        ))],
        duration: duration.clone(),
        evaluation: ir::EffectEvaluation::LiveObjects,
    };
    crate::oracle_node::operation::lower_operation(lowering, scope, &prohibition)?;
    Ok(true)
}
