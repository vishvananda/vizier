//! Targeted fixed-shield prevention clauses, with and without a rider that
//! turns the damage a shield prevented into counters at the next end step.

use crate::{
    DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject, DamageSourceSpec,
    EffectRecipient, EffectSpec, NumberExpr, PermanentType, PreventedDamageKind,
    TargetSpecPredicate,
};

pub(crate) fn targeted_prevention(amount: NumberExpr, rider: DamagePreventionRider) -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::Next(amount),
        subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
        source: DamageSourceSpec::Any,
        kind: PreventedDamageKind::Any,
        rider,
    })
}

/// A counter rider puts its counters on "that creature", so the shield it
/// rides on must target a creature.
pub(crate) fn counter_rider_target(predicate: &TargetSpecPredicate) -> bool {
    matches!(
        predicate,
        TargetSpecPredicate::PermanentTypes(types)
            if types.as_slice() == [PermanentType::Creature]
    )
}
