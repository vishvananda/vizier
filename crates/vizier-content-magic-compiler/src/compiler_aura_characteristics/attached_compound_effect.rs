use crate::{AbilityAst, EffectSpec, GrantedKeyword, StaticPermanentEffect};

pub(crate) fn add_keyword_and_subtype(
    power: i64,
    toughness: i64,
    keyword: GrantedKeyword,
    subtype: &str,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: crate::compiler_static::attached_creature_selector(Vec::new()),
            effects: vec![
                StaticPermanentEffect::ModifyPowerToughness { power, toughness },
                StaticPermanentEffect::GrantKeyword(keyword),
                StaticPermanentEffect::ChangeCardTypes {
                    card_types: Vec::new(),
                    subtype: Some(subtype.to_owned()),
                    type_change: crate::CardTypeChangeMode::RetainExisting,
                },
            ],
        }),
        "static.attached_composite_characteristics",
        "continuous.attached_characteristics",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{EffectSpec, GrantedKeyword, PermanentType, StaticPermanentEffect};

    pub(crate) fn combines_attached_pump_keyword_and_additive_subtype() {
        let compiled = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "Enchanted creature gets +1/+1, has menace, and is a Symbiote in addition to its other types.",
        );
        let crate::AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
            panic!("one static effect");
        };
        assert_eq!(
            compiled.syntax_form,
            "static.attached_composite_characteristics"
        );
        assert_eq!(compiled.mechanic_id, "continuous.attached_characteristics");
        let [EffectSpec::StaticSelectedPermanentEffects { selector, effects }] = effects.as_slice()
        else {
            panic!("selected continuous effects");
        };
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(
            effects,
            &[
                StaticPermanentEffect::ModifyPowerToughness {
                    power: 1,
                    toughness: 1,
                },
                StaticPermanentEffect::GrantKeyword(GrantedKeyword::Menace),
                StaticPermanentEffect::ChangeCardTypes {
                    card_types: Vec::new(),
                    subtype: Some("Symbiote".to_owned()),
                    type_change: crate::CardTypeChangeMode::RetainExisting,
                },
            ]
        );
    }
}
