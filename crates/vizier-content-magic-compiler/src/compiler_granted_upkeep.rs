use super::{AbilityAst, EffectRecipient, EffectSpec, ManaCostExpr, activated_effects};

pub(crate) fn grant_upkeep(
    activation: crate::ActivationSpec,
    target: crate::TargetSpecPredicate,
    granted_syntax: &'static str,
    granted_mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    let cumulative = crate::compiler_source_counters::cumulative_upkeep_ast(
        ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(1)],
        },
        crate::CounterKind::Music,
        false,
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::Source,
            regeneration_allowed: true,
        },
    );
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(crate::CounterKind::Music),
                    amount: crate::CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::GiveAbility {
                    recipient: EffectRecipient::Target,
                    granted: Box::new(cumulative),
                    granted_syntax,
                    granted_mechanic,
                    granted_ability_ordinal: 0,
                },
            ],
            None,
        ),
        "activated.target_music_counter_grant_upkeep",
        "counter.music_and_granted_ability",
    )
}
