//! "Exile them at the beginning of the next end step": a delayed trigger over
//! exactly the tokens that this resolution created (603.7, 603.7c). The body
//! is one of the captured-set payloads, so a token that left does nothing.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, Capability, CaptureKind, CaptureSpec, Operation, Program,
    ValueType,
};

use super::super::bindings::{Extent, Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::Objects;

/// `None` when the body does not read a creation of this program.
pub(super) fn register(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation: action, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (objects, payload) = payload(action)?;
    let ir::ObjectSet::Created(receipt) = objects else {
        return None;
    };
    // One creation has a result of its own. A copy of each object is read
    // from what entered during the instruction.
    if !scope.creations.contains_key(&receipt.0)
        && !super::super::performed::entered(scope, receipt.0, false)
    {
        return None;
    }
    Some(schedule(
        lowering,
        scope,
        operation,
        (objects, receipt.0),
        payload,
    ))
}

/// The engine program of a printed movement of the whole set.
fn payload(action: &ir::Operation) -> Option<(&ir::ObjectSet, Program)> {
    if let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = action
        && qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        return Some((objects, vizier_content_magic::captured_set_exile_program()));
    }
    if let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects,
        choose: None,
    } = action
    {
        return Some((
            objects,
            vizier_content_magic::mobilize_program::sacrifice_program(),
        ));
    }
    if let ir::Operation::Destroy {
        objects,
        regeneration,
    } = action
    {
        return Some((
            objects,
            vizier_content_magic::captured_set_destroy_program(*regeneration),
        ));
    }
    None
}

fn schedule(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (objects, receipt): (&ir::ObjectSet, u32),
    payload: Program,
) -> Lowered<()> {
    let Some(boundary) = super::general::boundary(operation) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed trigger of a created set that waits for an event"),
        ));
    };
    // The capture stays for the rest of the resolution, so no instruction can
    // follow this one.
    if scope.resolution == Resolution::Other
        || scope.scheduled.is_some()
        || scope.extent == Extent::Branch
        || scope.extent == Extent::Step && !scope.final_step
        || !scope.emitter.capture_available(CREATED_OBJECTS_CAPTURE)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine(
                "delayed trigger of created tokens in a mode or before a later instruction",
            ),
        ));
    }
    let Objects::Set(created, _) =
        super::super::tokens::created::set(lowering, scope, objects, receipt)?
    else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("delayed trigger of this created set"),
        ));
    };
    scope.emitter.capture(CaptureSpec {
        tag: CREATED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: CREATED_OBJECTS_CAPTURE,
        value: created,
    });
    let linked = scope.ability();
    let timing = scope.emitter.register(ValueType::ScheduleBoundary);
    scope.emitter.push(Operation::ConstScheduleBoundary {
        out: timing,
        value: boundary,
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::ScheduleProgram));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ScheduleProgram,
        inputs: vec![linked, timing],
        continuation_slot: None,
        item_bound: 1,
    });
    scope.scheduled = Some(Box::new(super::super::group::scheduled_part(
        crate::TriggerStep::from(boundary.step),
        payload,
    )));
    Ok(())
}
