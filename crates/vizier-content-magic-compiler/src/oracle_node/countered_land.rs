use super::{Effect, Resolution, Scope, ir};

pub(super) fn countered_land(scope: &mut Scope, effect: &Effect<'_>) -> bool {
    if let Some((slot, index, counter)) = scope.target_counter_placement
        && scope.final_step
        && scope.resolution == Resolution::Activated
        && scope.bindings.single_permanent_target()
        && scope.land_type_targets.contains(&slot)
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && matches!(effect.affected, ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot: target_slot, index: target_index })) if target_slot.0 == slot && *target_index == index)
        && let ir::Duration::WhileMatches {
            object: ir::ObjectRef::Affected,
            filter:
                ir::ObjectFilter::Counters {
                    kind: Some(kind),
                    comparison: ir::Comparison::Greater,
                    value: ir::Expr::Constant(0),
                },
        } = effect.duration
        && super::super::vocabulary::resolved_counter(kind) == Some(counter)
        && let [ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(types)))] =
            effect.changes
        && let [land] = types.as_slice()
        && let Some(land) = super::super::vocabulary::land_type(land)
        && let Some(target) = scope.bindings.target(slot, index)
        && scope
            .emitter
            .countered_land_type(target.register, counter, land)
    {
        scope.target_counter_placement = None;
        return true;
    }
    false
}
