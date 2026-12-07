#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec};

    pub(crate) fn attached_characteristic_and_granted_activation_parse_as_distinct_abilities() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature\nEnchanted creature gets +2/+1 and has \"{R}: This creature gains trample until end of turn.\"",
            "Enchantment — Aura",
        );
        assert!(card.abilities.iter().any(|ability| matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::StaticPowerToughness {
                power: 2,
                toughness: 1,
                ..
            }]
        )));
        assert!(card.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::StaticGrantAbility { granted, .. }
                if matches!(granted.as_ref(), AbilityAst::ActivatedEffects { .. })
        )));
    }
}
