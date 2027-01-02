//! A delayed trigger for the next step of one player who is not "you", such
//! as "at the beginning of their next upkeep" (rule 603.7). The creator
//! captures the player, and the registration keeps it beside the values of the
//! payload. So a later change of an owner, a controller or a target of the
//! creator does not change whose step it is (rule 603.7c).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{VisitorMut, WalkMut};
use vizier_rules::{
    CaptureKind, CaptureSpec, Operation, SCHEDULED_TURN_PLAYER_CAPTURE, ScheduleBoundaryKind,
    ScheduleStep, ValueType,
};

use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{objects, players};

/// The boundary and the player of such a trigger.
pub(super) fn of(operation: &ir::Operation) -> Option<(ScheduleBoundaryKind, &ir::PlayerRef)> {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        ..
    } = operation
    else {
        return None;
    };
    let ir::EventSpec::Turn {
        players: ir::PlayerSet::One(player),
        point,
    } = event.as_ref()
    else {
        return None;
    };
    if matches!(player, ir::PlayerRef::AbilityController) {
        return None;
    }
    let step = match point {
        ir::TurnPoint::UpkeepBegins => ScheduleStep::Upkeep,
        ir::TurnPoint::EndStepBegins => ScheduleStep::End,
        ir::TurnPoint::DrawStepBegins
        | ir::TurnPoint::CombatEnds
        | ir::TurnPoint::CleanupStepBegins
        | ir::TurnPoint::MainPhaseBegins
        | ir::TurnPoint::FirstMainPhaseBegins
        | ir::TurnPoint::SecondMainPhaseBegins
        | ir::TurnPoint::PostcombatMainPhaseBegins
        | ir::TurnPoint::CombatBegins
        | ir::TurnPoint::DeclareAttackersStepBegins
        | ir::TurnPoint::ExtraTurnBegins => return None,
    };
    Some((ScheduleBoundaryKind::captured_player(step), player))
}

struct AsActivePlayer<'a>(&'a ir::PlayerRef);

impl VisitorMut for AsActivePlayer<'_> {
    fn player_ref_end(&mut self, player: &mut ir::PlayerRef) {
        if players::same_player(player, self.0) {
            *player = ir::PlayerRef::Active;
        }
    }
}

/// The body with the captured player as the active player. The ability
/// triggers and resolves in a step of that player's turn, so no other player
/// can be the active player while the body is read.
pub(super) fn in_their_turn(body: &ir::Program, player: &ir::PlayerRef) -> ir::Program {
    let mut body = body.clone();
    body.walk_mut(&mut AsActivePlayer(player));
    body
}

/// Capture the player immediately before the schedule that waits for a step
/// of that player. Preserve a target even when the target is the controller. A
/// bare controller parameter belongs to the resolving program alone.
pub(in crate::oracle_node) fn capture(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    if !scope
        .emitter
        .capture_available(SCHEDULED_TURN_PLAYER_CAPTURE)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("second delayed turn player"),
        ));
    }
    let player = players::lower_player(lowering, scope, player)?;
    let value = objects::as_target(scope, player);
    scope.emitter.capture(CaptureSpec {
        tag: SCHEDULED_TURN_PLAYER_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Target,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: SCHEDULED_TURN_PLAYER_CAPTURE,
        value,
    });
    Ok(())
}

#[test]
fn only_a_step_of_another_player_is_kept_and_only_that_player_is_rewritten() {
    let operation = |player: serde_json::Value, point: &str| -> ir::Operation {
        let loses = |player: serde_json::Value| serde_json::json!({"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"LoseLife","args":{"players":{"kind":"One","args":player},"amount":{"kind":"Constant","args":1}}}}});
        serde_json::from_value(serde_json::json!({
            "kind": "CreateDelayedTrigger",
            "args": {
                "start": "Immediately",
                "event": {"Turn":{"players":{"kind":"One","args":player},"point":point}},
                "body": {"instructions":[loses(player.clone()), loses(serde_json::json!({"kind":"AbilityController"}))]}
            }
        }))
        .unwrap()
    };
    let observed = serde_json::json!({"kind":"EventSubject"});
    for (point, step) in [
        ("UpkeepBegins", ScheduleStep::Upkeep),
        ("EndStepBegins", ScheduleStep::End),
    ] {
        let operation = operation(observed.clone(), point);
        let (boundary, player) = of(&operation).expect("the step of another player");
        assert_eq!(boundary, ScheduleBoundaryKind::captured_player(step));
        assert!(matches!(player, ir::PlayerRef::EventSubject));
        let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
            panic!("delayed trigger")
        };
        let body = format!("{:?}", in_their_turn(body, &ir::PlayerRef::EventSubject));
        assert!(body.contains("Active") && body.contains("AbilityController"));
        assert!(!body.contains("EventSubject"), "{body}");
    }
    // No registration waits for the draw step of a kept player.
    assert!(of(&operation(observed, "DrawStepBegins")).is_none());
    let you = serde_json::json!({"kind":"AbilityController"});
    assert!(of(&operation(you, "UpkeepBegins")).is_none());
}
