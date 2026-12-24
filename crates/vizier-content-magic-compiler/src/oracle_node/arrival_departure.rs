use super::super::{body, operation};
use super::{Lowered, Lowering, NodeCapability, Scope, ir};

/// Consume a granted companion and its original battlefield move together.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<()> {
    let same = |object: &ir::ObjectRef| {
        matches!(object,
            ir::ObjectRef::Result { result: id, index: 0, phase: ir::ObjectPhase::After } if id.0 == result)
    };
    if !scope.final_step
        || !scope.whole_step
        || !matches!(limit, ir::ReplacementLimit::UntilExpired)
        || !matches!(duration, ir::Duration::WhileOnBattlefield(object) if same(object))
        || !matches!(event, ir::ReplacementEvent::Object { event: ir::ReplacedObjectEvent::LeavesBattlefield, objects: ir::ObjectFilter::SameObject(object) } if same(object))
        || !body::departure_exile_fact(body)
    {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no departure replacement for this arrival"),
        ));
    }
    let Some(target) = scope.battlefield_transition_producers.remove(&result) else {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Binding("arrival move"),
        ));
    };
    let Some(operands) = scope.emitter.take_last_move_operands(result, target) else {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Binding("adjacent arrival move"),
        ));
    };
    let ability = scope.ability();
    // Patched to the companion ordinal by group::with_companion.
    let ordinal = scope.emitter.constant(0);
    let enabled = scope.emitter.register(vizier_rules::ValueType::Bool);
    scope.emitter.push(vizier_rules::Operation::ConstBool {
        out: enabled,
        value: true,
    });
    let zero = scope.emitter.constant(0);
    let disabled = scope.emitter.register(vizier_rules::ValueType::Bool);
    scope.emitter.push(vizier_rules::Operation::ConstBool {
        out: disabled,
        value: false,
    });
    operation::apply(
        scope,
        vizier_rules::ActionKind::CounteredObjectRelocation,
        vec![
            operands[0],
            operands[1],
            operands[2],
            ability,
            ordinal,
            enabled,
            enabled,
            zero,
            zero,
            disabled,
        ],
        1,
    );
    scope
        .emitter
        .require(vizier_rules::Capability::CounterChangeProposal);
    scope.scheduled = scope.arrival_grant.take().map(|(_, part)| part);
    Ok(())
}

pub(super) fn damaged_exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    if let ir::ReplacementEvent::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects: ir::ObjectFilter::AllOf(filters),
    } = event
        && matches!(limit, ir::ReplacementLimit::UntilExpired)
        && matches!(duration, ir::Duration::EndOfTurn)
        && matches!(body.instructions.as_slice(), [instruction] if matches!(super::modification(instruction), Some(ir::EventChange::SetDestination(ir::Destination::Exile))))
    {
        return super::super::continuous::damage_history::apply(
            lowering,
            scope,
            filters,
            vizier_rules::CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
        );
    }
    Ok(false)
}
