//! Step payloads with a player fixed by the resolving spell (CR 603.7,
//! 608.2h). The delayed trigger is still controlled by the creator.
use super::{
    Lowered, Lowering, NodeCapability, Operation, ProgramKind, ScheduleBoundaryKind, Scope,
    ValueType, ir,
};
use crate::oracle_node::{body, frame, group, objects, operation, players};
use vizier_content_magic::{EventRole, event_parameter, tag_event_parameter};
use vizier_rules::{CaptureKind, CaptureSpec, SCHEDULED_REFERENCE_CAPTURE};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    boundary: ScheduleBoundaryKind,
) -> Option<Lowered<()>> {
    if scope.scheduled.is_some() {
        return sibling(lowering, scope, operation, body, boundary);
    }
    if let Some(result) = target_draws(lowering, scope, operation, body, boundary) {
        return Some(result);
    }
    let [
        ir::Instruction::Optional {
            decider,
            body: choice,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::DrawUpTo {
                    players: ir::PlayerSet::One(drawer),
                    amount,
                },
            ..
        },
    ] = choice.instructions.as_slice()
    else {
        return None;
    };
    let ir::PlayerRef::ControllerOf(target) = decider else {
        return None;
    };
    let ir::ObjectRef::Target { slot, index } = target.as_ref() else {
        return None;
    };
    let target = scope.bindings.target(slot.0, *index)?.register;
    if !players::same_player(drawer, decider)
        || !scope.bindings.spell_targets.contains(&target)
        || !scope.emitter.has_no_captures()
        || scope.emitter.depth() != 0
    {
        return None;
    }
    Some((|| {
        // Save the player while the spell is on the stack. A captured spell
        // could cease to exist before the delayed decision is made.
        let player = players::lower_player(lowering, scope, decider)?;
        let value = objects::as_target(scope, player);
        scope.emitter.capture(CaptureSpec {
            tag: SCHEDULED_REFERENCE_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: SCHEDULED_REFERENCE_CAPTURE,
            value,
        });
        let mut later = Scope {
            resolution: super::Resolution::Triggered,
            ..Scope::default()
        };
        let drawer = later.emitter.parameter(ValueType::Player);
        later.emitter.begin_body();
        // CR 608.2d. Choosing zero already declines this sole instruction.
        operation::draw_up_to::for_player(lowering, &mut later, drawer, amount)?;
        let awaits = later.emitter.awaits_cursor();
        let mut program = later.emitter.finish(ProgramKind::TriggerResolution);
        tag_event_parameter(&mut program, EventRole::Player, drawer);
        frame::ordered(lowering, body, &program)?;
        frame::delayed_waits(
            lowering,
            body,
            &program,
            awaits,
            NodeCapability::Engine("delayed decision by a captured player"),
        )?;
        let step = crate::TriggerStep::from(boundary.step);
        scope.scheduled = Some(Box::new(group::scheduled_part(step, program)));
        super::register(scope, boundary);
        Ok(())
    })())
}

/// "Target player draws a card at the beginning of the next turn's upkeep."
/// The creator keeps the player who is its target (rule 603.7c).
fn target_draws(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    boundary: ScheduleBoundaryKind,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Draw {
                    players: ir::PlayerSet::One(drawer @ ir::PlayerRef::Target { slot, index }),
                    amount,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let target = scope.bindings.target(slot.0, *index)?.register;
    let waits = matches!(
        operation,
        ir::Operation::CreateDelayedTrigger {
            start: ir::DelayedStart::NextTurn,
            expires: None,
            ..
        }
    );
    if !waits
        || target.value_type != ValueType::Player
        || !scope.emitter.has_no_captures()
        || scope.emitter.depth() != 0
    {
        return None;
    }
    Some((|| {
        let player = players::lower_player(lowering, scope, drawer)?;
        let value = objects::as_target(scope, player);
        scope.emitter.capture(CaptureSpec {
            tag: SCHEDULED_REFERENCE_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: SCHEDULED_REFERENCE_CAPTURE,
            value,
        });
        let mut later = Scope {
            resolution: super::Resolution::Triggered,
            ..Scope::default()
        };
        let drawer = later.emitter.parameter(ValueType::Player);
        later.emitter.begin_body();
        let amount = crate::oracle_node::values::nonnegative(lowering, &mut later, amount)?;
        operation::propose(
            &mut later,
            vizier_rules::ProposalKind::Draw,
            vizier_rules::Capability::DrawProposal,
            &[drawer, amount],
        );
        let mut program = later.emitter.finish(ProgramKind::TriggerResolution);
        tag_event_parameter(&mut program, EventRole::Player, drawer);
        frame::ordered(lowering, body, &program)?;
        let step = crate::TriggerStep::from(boundary.step);
        scope.scheduled = Some(Box::new(group::scheduled_part(step, program)));
        super::register(scope, boundary);
        Ok(())
    })())
}

/// A second, independent step registration. The catalog stores its definition
/// in the other delayed link. It has no use for the first player's capture.
fn sibling(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    boundary: ScheduleBoundaryKind,
) -> Option<Lowered<()>> {
    let first = scope.scheduled.as_ref()?;
    let frame::NodeAbility::Triggered(first_trigger) = &first.ability else {
        return None;
    };
    if first.role != group::PartRole::Scheduled
        || first_trigger.body.scheduled.is_some()
        || event_parameter(&first_trigger.body.program, EventRole::Player).is_none()
        || !scope.final_step
        || scope.emitter.depth() != 0
        || !super::super::next_upkeep_draw(operation)
    {
        return None;
    }
    Some((|| {
        let mut later = Scope {
            resolution: super::Resolution::Triggered,
            ..Scope::default()
        };
        later.emitter.begin_body();
        body::lower_program(lowering, &mut later, body)?;
        let program = later.emitter.finish(ProgramKind::TriggerResolution);
        frame::ordered(lowering, body, &program)?;
        let mut part = group::scheduled_part(crate::TriggerStep::from(boundary.step), program);
        part.role = group::PartRole::ScheduledFollowup;
        let first = scope.scheduled.as_mut().expect("checked first step");
        let frame::NodeAbility::Triggered(trigger) = &mut first.ability else {
            unreachable!("checked first step")
        };
        trigger.body.scheduled = Some(Box::new(part));
        super::register_step(scope, boundary, true);
        Ok(())
    })())
}
