//! Scavenge is an ordinary graveyard activation, not a separate runtime verb.
use crate::ability_spec::ordinary_activation;
use crate::{
    AbilityAst, AbilityZone, ActivationSourceDisposition, ActivationTiming, CounterChangeAmount,
    CounterKind, EffectPrimitive, EffectRecipient, EffectSpec,
};

pub(crate) fn scavenge(mana_cost: crate::ManaCostExpr) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = ordinary_activation(mana_cost, false);
    activation.active_zones = Some(vec![AbilityZone::Graveyard]);
    activation.timing = ActivationTiming::Sorcery;
    activation.source_disposition = ActivationSourceDisposition::Exile;
    let predicate =
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]);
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
                    amount: CounterChangeAmount::SourcePower,
                    recipient: EffectRecipient::Target,
                },
            )],
            duration: None,
        },
        "keyword.scavenge_mana",
        "keyword.scavenge",
    )
}

/// Scavenge granted to a card pays that card's own mana cost.
pub(crate) fn source_cost_scavenge() -> (AbilityAst, &'static str, &'static str) {
    let (mut ability, syntax, mechanic) = scavenge(crate::ManaCostExpr { symbols: vec![] });
    if let AbilityAst::ActivatedEffects { activation, .. } = &mut ability {
        activation.mana_cost = None;
        activation.dynamic_mana_cost = Some(crate::ActivationManaCost::SourceObjectManaCost);
    }
    (ability, syntax, mechanic)
}

#[cfg(test)]
#[path = "compiler_activated_scavenge_tests.rs"]
pub(crate) mod tests;
