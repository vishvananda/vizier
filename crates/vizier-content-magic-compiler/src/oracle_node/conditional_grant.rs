use super::{
    AFFECTED, DurationKind, Effect, Lowered, Lowering, NodeCapability, Objects, Operation,
    Resolution, Scope, create_effect, ir, lower_subjects, objects,
};

/// A snapshot grant binds its nested frame independently of preceding steps.
/// The catalog admits the equivalence guard only for counter-payment triggers.
pub(super) fn conditional_ability_grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    ability: &ir::Ability,
) -> Lowered<()> {
    if scope.resolution != Resolution::Activated
        || !scope.final_step
        || !scope.continuous.is_empty()
        || scope.scheduled.is_some()
        || !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(effect.duration, ir::Duration::Indefinite)
        || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        || !scope.bindings.single_permanent_target()
    {
        return Err(lowering.refuse(
            "Change",
            ability,
            NodeCapability::Slot("conditional grant operands"),
        ));
    }
    let ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })) =
        effect.affected
    else {
        return Err(lowering.refuse(
            "Change",
            ability,
            NodeCapability::Slot("conditional grant target"),
        ));
    };
    if !scope.emitter.body_is_empty()
        && scope.conditional_grant_counter_prefix != Some((slot.0, *index))
    {
        return Err(lowering.refuse(
            "Change",
            ability,
            NodeCapability::Binding("conditional grant preceding effects"),
        ));
    }
    scope.conditional_grant_counter_prefix = None;
    let previous_origin = std::mem::replace(
        &mut lowering.origin,
        super::super::context::AbilityOrigin::Granted,
    );
    let nested = lowering.field("GrantAbilityIfAbsent", |lowering| {
        super::super::frame::lower_ability(lowering, ability)
    });
    lowering.origin = previous_origin;
    let nested = nested?;
    let super::super::frame::NodeAbility::Triggered(trigger) = &nested else {
        return Err(lowering.refuse(
            "Change",
            ability,
            NodeCapability::Slot("comparable trigger"),
        ));
    };
    if trigger.condition.is_some()
        || !matches!(
            trigger.body.payment.as_deref().map(|payment| &payment.cost),
            Some(crate::ResolutionPaymentCostSpec::PerSourceCounter { .. })
        )
        || trigger.body.payment_branches.is_some()
        || trigger.body.payment_preparation.is_some()
        || trigger.body.payment_alternate.is_some()
        || trigger.body.scheduled.is_some()
    {
        return Err(lowering.refuse(
            "Change",
            ability,
            NodeCapability::Slot("comparable counter payment"),
        ));
    }
    let affected = lower_subjects(lowering, scope, effect.affected, false)?;
    let Objects::One(object) = affected else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("one grant recipient"),
        ));
    };
    let ability_register = scope.ability();
    if let Some(source) = scope.bindings.bound_source_object() {
        scope.emitter.capture_source(source);
    }
    let target = objects::as_target(scope, object);
    scope.emitter.capture(AFFECTED);
    scope.emitter.push(Operation::Capture {
        capture_tag: AFFECTED.tag,
        value: target,
    });
    create_effect(scope, ability_register, DurationKind::Permanent, None);
    scope.scheduled = Some(Box::new(super::super::group::part(
        nested,
        super::super::group::PartRole::EquivalentGrantCompanion,
    )));
    Ok(())
}
