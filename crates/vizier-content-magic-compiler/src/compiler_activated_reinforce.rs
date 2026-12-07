//! CR 702.77: a hand activation using the ordinary discard cost and counter effect.
use crate::ability_spec::ordinary_activation;
use crate::{
    AbilityAst, AbilityZone, ActivationSourceDisposition, CounterChangeAmount, CounterKind,
    EffectPrimitive, EffectRecipient, EffectSpec, ManaCostExpr, PermanentType, TargetSpecPredicate,
};

pub(crate) fn reinforce(
    amount: i64,
    mana_cost: ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = ordinary_activation(mana_cost, false);
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    activation.source_disposition = ActivationSourceDisposition::Discard;
    let predicate = TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]);
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: vec![crate::ability_spec::one(predicate)],
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(CounterKind::PlusOnePlusOne),
                    amount: CounterChangeAmount::Fixed(amount),
                    recipient: EffectRecipient::Target,
                },
            )],
            duration: None,
        },
        "keyword.reinforce_mana",
        "keyword.reinforce",
    )
}

#[cfg(test)]
#[path = "compiler_activated_reinforce_tests.rs"]
pub(crate) mod tests;
