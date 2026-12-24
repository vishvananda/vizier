use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    NumberVariable, TargetSpecPredicate,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    let [
        EffectSpec::Primitive(EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Variable(NumberVariable::Star),
            recipient: EffectRecipient::Target,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Activated
        || target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || target_spec.predicate != TargetSpecPredicate::AttackingOrBlockingCreature
    {
        return None;
    }

    crate::compiler_damage_source_power::lower(spec)
}
