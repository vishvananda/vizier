//! Continuous and replacement effects restricted by this turn's damage.
use super::{
    CapturedRuleKind, DurationKind, Effect, Lowered, Lowering, Scope, apply_rule, ir, objects,
};

pub(super) fn prevent_regeneration(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
) -> Lowered<bool> {
    if let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    }) = effect.affected
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(
            effect.changes,
            [ir::Change::Rule(ir::RuleChange::Prohibit(
                ir::ObjectAction::Regenerate
            ))]
        )
    {
        return apply(
            lowering,
            scope,
            filters,
            CapturedRuleKind::CantRegenerateDamagedBySource,
        );
    }
    Ok(false)
}

pub(in crate::oracle_node) fn apply(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filters: &[ir::ObjectFilter],
    rule: CapturedRuleKind,
) -> Lowered<bool> {
    if let Some(source) = super::super::event_subject::creature_damage_history(filters)
        && matches!(source, ir::ObjectRef::Target { slot, index }
            if scope.bindings.target(slot.0, *index).is_some_and(|target| target.permanent))
    {
        let target = objects::lower_object(lowering, scope, source)?;
        scope.ability();
        apply_rule(scope, rule, target, DurationKind::UntilEndOfTurn);
        return Ok(true);
    }
    Ok(false)
}
