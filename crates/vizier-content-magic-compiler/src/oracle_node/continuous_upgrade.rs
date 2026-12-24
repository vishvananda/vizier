use super::super::{context, frame, group};
use super::{Change, Effect, Emission, Lowered, Lowering, NodeCapability, Scope, ir};

pub(super) fn check(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    if scope.source_subtype_guard {
        if !matches!(effect.source, ir::ObjectRef::Source)
            || !matches!(
                effect.affected,
                ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
            )
            || !matches!(effect.duration, ir::Duration::Indefinite)
            || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("effect on the subtypes of this source"),
            ));
        }
        scope.source_subtype_guard = false;
    }
    Ok(())
}

pub(super) fn grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    subject: Option<&ir::ObjectRef>,
    ability: &ir::Ability,
) -> Lowered<Change> {
    if !matches!(subject, Some(ir::ObjectRef::Source)) || scope.scheduled.is_some() {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("a granted static ability that needs a second definition"),
        ));
    }
    let previous = std::mem::replace(&mut lowering.origin, context::AbilityOrigin::Granted);
    let granted = lowering.field("GrantAbility", |lowering| {
        frame::lower_ability(lowering, ability)
    });
    lowering.origin = previous;
    let granted = granted?;
    if !matches!(granted, frame::NodeAbility::Static(_)) {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("a granted static ability that needs a second definition"),
        ));
    }
    scope.scheduled = Some(Box::new(group::part(
        granted,
        group::PartRole::ContinuousGrantCompanion,
    )));
    Ok(Change {
        kind: Emission::GrantedStatic,
        values: Vec::new(),
        constants: None,
    })
}
