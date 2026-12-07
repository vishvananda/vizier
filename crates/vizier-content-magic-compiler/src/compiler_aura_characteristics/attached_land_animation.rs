use crate::{EffectSpec, GrantedKeyword, PermanentType, StaticPermanentEffect};

#[cfg(test)]
pub(super) use tests::assert_contract;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AbilityAst, ManaColor};

    pub(crate) fn assert_contract() {
        animates_the_attached_land_and_keeps_its_land_type();
    }

    fn animates_the_attached_land_and_keeps_its_land_type() {
        let compiled = crate::compiler_aura::compile_attached_fixture(
            "land",
            "Enchanted land is a 2/2 blue Elemental creature with flying. It's still a land.",
        );
        assert!(matches!(
            &compiled.ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::StaticSelectedPermanentEffects {
                    selector,
                    effects,
                }] if selector.permanent_types == [PermanentType::Land]
                    && selector.object_relation == crate::StaticObjectRelation::AttachedToSource
                    && effects == &[
                        StaticPermanentEffect::ChangeCardTypes {
                            card_types: vec![PermanentType::Creature],
                            subtype: Some("Elemental".to_owned()),
                            type_change: crate::CardTypeChangeMode::RetainExisting,
                        },
                        StaticPermanentEffect::SetColors(vec![ManaColor::Blue]),
                        StaticPermanentEffect::SetBasePowerToughness { power: 2, toughness: 2 },
                        StaticPermanentEffect::GrantKeyword(GrantedKeyword::Flying),
                    ]
                )
        ));
    }
}
