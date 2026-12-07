#[cfg(test)]
use crate::{CardTypeChangeMode, EffectSpec, PermanentType, StaticPermanentEffect};

#[cfg(test)]
pub(crate) fn assert_packet_contract() {
    tests::compiles_attached_land_as_a_vigilant_hasty_spirit();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AbilityAst, GrantedKeyword, ManaColor, StaticObjectRelation};

    pub(super) fn compiles_attached_land_as_a_vigilant_hasty_spirit() {
        let compiled = crate::compiler_aura::compile_attached_fixture(
            "land",
            "Enchanted land is a 4/5 green Spirit creature with vigilance and haste. It's still a land.",
        );
        let AbilityAst::StaticEffects {
            effects: static_effects,
            ..
        } = &compiled.ast
        else {
            panic!("static effects expected");
        };
        let [EffectSpec::StaticSelectedPermanentEffects { selector, effects }] =
            static_effects.as_slice()
        else {
            panic!("one attached-land effect expected");
        };
        assert_eq!(selector.permanent_types, [PermanentType::Land]);
        assert_eq!(
            selector.object_relation,
            StaticObjectRelation::AttachedToSource
        );
        assert_eq!(
            effects,
            &[
                StaticPermanentEffect::ChangeCardTypes {
                    card_types: vec![PermanentType::Creature],
                    subtype: Some("Spirit".to_owned()),
                    type_change: CardTypeChangeMode::RetainExisting,
                },
                StaticPermanentEffect::SetColors(vec![ManaColor::Green]),
                StaticPermanentEffect::SetBasePowerToughness {
                    power: 4,
                    toughness: 5,
                },
                StaticPermanentEffect::GrantKeyword(GrantedKeyword::Vigilance),
                StaticPermanentEffect::GrantKeyword(GrantedKeyword::Haste),
            ]
        );
    }
}
