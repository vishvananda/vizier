//! The rules of the planar die that a phenomenon states for a time (rules
//! 312 and 901). Each is one rule that the engine keeps for the controller of
//! the effect until the duration ends.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{CapturedRuleKind, DurationEvent, DurationKind, DurationPlayer};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{continuous, duration, objects};

/// "Each blank roll of the planar die is a chaos roll until a player
/// planeswalks away from a plane".
pub(super) fn blank_rolls_are_chaos(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    operands: &[ir::Operand],
    until: &ir::Duration,
) -> Lowered<()> {
    let away_from_a_plane = matches!(
        until,
        ir::Duration::UntilEvent(event)
            if duration::occurrence(event) == Some(DurationEvent::Planeswalk)
    );
    if !operands.is_empty() || !away_from_a_plane {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("planar die rule of another duration"),
        ));
    }
    keep(
        scope,
        CapturedRuleKind::BlankPlanarRollsAreChaos,
        DurationKind::UntilOccurrence(DurationEvent::PlaneswalkAwayFromPlane),
    );
    Ok(())
}

/// "Until your next turn, if a player would planeswalk as a result of rolling
/// the planar die, chaos ensues instead" (rule 614.1a). `false` is another
/// replacement.
pub(super) fn planeswalk_by_die(
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    until: &ir::Duration,
    body: &ir::Program,
) -> bool {
    let chaos_instead = matches!(
        body.instructions.as_slice(),
        [
            ir::Instruction::Effect {
                operation: ir::Operation::ModifyEvent {
                    change: ir::EventChange::Cancel
                },
                ..
            },
            ir::Instruction::Effect {
                operation: ir::Operation::Keyword {
                    action: ir::KeywordAction::ChaosEnsues,
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
                ..
            },
        ]
    );
    let stated = matches!(
        event,
        ir::ReplacementEvent::Player {
            event: ir::ReplacedPlayerEvent::PlaneswalkByDie,
            players: ir::PlayerSet::All,
        }
    ) && matches!(limit, ir::ReplacementLimit::UntilExpired)
        && matches!(
            until,
            ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController)
        );
    if !(stated && chaos_instead) {
        return false;
    }
    keep(
        scope,
        CapturedRuleKind::PlaneswalkByDieIsChaos,
        DurationKind::UntilNextTurn {
            player: DurationPlayer::EffectController,
        },
    );
    true
}

fn keep(scope: &mut Scope, rule: CapturedRuleKind, until: DurationKind) {
    let controller = scope.controller();
    let subject = objects::as_target(scope, controller);
    continuous::apply_rule(scope, rule, subject, until);
}
