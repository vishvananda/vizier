#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, CardTypeChangeMode, EffectSpec, GrantedKeyword, ManaColor, PermanentType,
        StaticPermanentEffect,
    };

    pub(crate) fn attached_land_animation_sets_types_stats_color_and_haste() {
        assert_eq!(
            crate::rules_text::characteristic_subtype_tag("Spirit"),
            Some(16)
        );
        let compiled = crate::compiler_aura::compile_attached_fixture(
            "land",
            "Enchanted land is a 3/3 red Spirit creature with haste. It's still a land.",
        );
        let AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
            panic!("one static animation expected");
        };
        assert_eq!(
            effects,
            &[EffectSpec::StaticSelectedPermanentEffects {
                selector: super::super::attached_selector(PermanentType::Land),
                effects: vec![
                    StaticPermanentEffect::ChangeCardTypes {
                        card_types: vec![PermanentType::Creature],
                        subtype: Some("Spirit".to_owned()),
                        type_change: CardTypeChangeMode::RetainExisting,
                    },
                    StaticPermanentEffect::SetColors(vec![ManaColor::Red]),
                    StaticPermanentEffect::SetBasePowerToughness {
                        power: 3,
                        toughness: 3
                    },
                    StaticPermanentEffect::GrantKeyword(GrantedKeyword::Haste),
                ],
            }]
        );
    }
}
