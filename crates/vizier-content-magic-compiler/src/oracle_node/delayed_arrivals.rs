//! Pass a committed move result into the separate delayed resolution.
use super::{
    ActionKind, Capability, Extent, Lowered, Lowering, NodeCapability, Operation, ProgramKind,
    Resolution, ScheduleBoundaryKind, ScheduleStep, Scope, ValueType, ir,
};

pub(super) fn register(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
    boundary: ScheduleBoundaryKind,
) -> Option<Lowered<()>> {
    if scope.extent != Extent::Step
        || scope.scheduled.is_some()
        || scope.resolution == Resolution::Other
        || !matches!(boundary.step, ScheduleStep::End | ScheduleStep::Upkeep)
    {
        return None;
    }
    let mut producers = scope
        .transition_producers
        .iter()
        .chain(scope.transitions_after.keys());
    let result = *producers.next()?;
    if producers.next().is_some() {
        return None;
    }
    // A body that ignores the arrivals is for the other delayed triggers,
    // except as the last instruction before the next end step.
    if !(reads(body, result)
        || scope.final_step && boundary == ScheduleBoundaryKind::any(ScheduleStep::End))
    {
        return None;
    }
    Some((|| {
        let invalid = |l: &mut Lowering| {
            l.refuse(
                "Program",
                body,
                NodeCapability::Engine("delayed trigger of arrivals with this body"),
            )
        };
        // A choice or a payment has its own continuation and must travel
        // with its own frame. Only an unconditional move is admitted here.
        if !matches!(body.instructions.as_slice(), [ir::Instruction::Effect{operation:ir::Operation::Move{qualifiers,..},..}] if qualifiers.is_empty())
        {
            return Err(invalid(lowering));
        }
        let mut later = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let set = later.emitter.parameter(ValueType::ObjectSet);
        later
            .transitions_after
            .insert(result, (set, vizier_rules::MAXIMUM_BOUNDED_ITEMS));
        later.emitter.begin_body();
        lowering.field("body", |l| {
            super::super::body::lower_program(l, &mut later, body)
        })?;
        let payload = later.emitter.finish(ProgramKind::TriggerResolution);
        if !vizier_content_magic::delayed_arrivals::owner_return(&payload) {
            return Err(invalid(lowering));
        }
        if scope.transition_producers.contains(&result) {
            scope
                .emitter
                .bind_move_arrivals(result)
                .ok_or_else(|| invalid(lowering))?;
        }
        let ability = scope.ability();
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
            inputs: vec![ability, timing],
            continuation_slot: None,
            item_bound: 1,
        });
        scope.scheduled = Some(Box::new(super::super::group::scheduled_part(
            crate::TriggerStep::from(boundary.step),
            payload,
        )));
        Ok(())
    })())
}

/// Whether the body moves the cards that the instruction of `result` moved.
fn reads(body: &ir::Program, result: u32) -> bool {
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::Move { objects, .. },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let moved = if let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Exile,
    } = objects
    {
        objects.as_ref()
    } else {
        objects
    };
    super::super::move_results::arrival_source(moved).is_some_and(|(source, _)| source == result)
}
