#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, GrantedKeyword};

    pub(crate) fn parses_attached_haste_and_activated_damage_grant() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature\nEnchanted creature has haste and \"{T}: This creature deals 1 damage to any target.\"",
            "Enchantment — Aura",
        );
        assert!(card.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [crate::EffectSpec::StaticSelectedPermanentEffects {
                    selector, effects,
                }] if selector.object_relation == crate::StaticObjectRelation::AttachedToSource
                    && effects.as_slice() == [crate::StaticPermanentEffect::GrantKeyword(GrantedKeyword::Haste)])
        )));
        assert!(card.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::StaticGrantAbility { selector, granted, .. }
                if selector.object_relation == crate::StaticObjectRelation::AttachedToSource
                    && matches!(granted.as_ref(), AbilityAst::ActivatedEffects { .. })
        )));
    }
}
