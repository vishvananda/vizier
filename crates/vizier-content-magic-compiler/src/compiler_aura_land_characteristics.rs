#[cfg(test)]
use crate::{AbilityAst, CardTypeChangeMode, EffectSpec, PermanentType, StaticPermanentEffect};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ManaColor;

    pub(super) fn enchanted_land_becomes_a_colored_creature_and_stays_a_land(
        compiled: &crate::CompiledAbility,
    ) {
        let AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
            panic!("one attached land static ability");
        };
        assert_eq!(compiled.syntax_form, "static.attached_base_characteristics");
        assert_eq!(compiled.mechanic_id, "continuous.attached_characteristics");
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects {
                selector,
                effects: changes,
            }] if selector.permanent_types == [PermanentType::Land]
                && selector.attached_to_source()
                && changes == &[
                    StaticPermanentEffect::ChangeCardTypes {
                        card_types: vec![PermanentType::Creature],
                        subtype: Some("Ooze".to_owned()),
                        type_change: CardTypeChangeMode::RetainExisting,
                    },
                    StaticPermanentEffect::SetColors(vec![ManaColor::Black]),
                    StaticPermanentEffect::SetBasePowerToughness {
                        power: 3,
                        toughness: 3,
                    },
                ]
        ));
    }

    pub(super) fn enchanted_land_can_gain_trample_with_its_creature_characteristics(
        compiled: &crate::CompiledAbility,
    ) {
        let AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
            panic!("one attached land static ability");
        };
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                if selector.permanent_types == [PermanentType::Land]
                    && selector.attached_to_source()
                    && effects.ends_with(&[
                        StaticPermanentEffect::SetBasePowerToughness {
                            power: 4,
                            toughness: 2,
                        },
                        StaticPermanentEffect::GrantKeyword(crate::GrantedKeyword::Trample),
                    ])
        ));
    }

    fn enchanted_creature_gets_the_flagbearer_subtype(compiled: &crate::CompiledAbility) {
        let AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
            panic!("one attached creature static ability");
        };
        assert_eq!(compiled.syntax_form, "static.attached_base_characteristics");
        assert_eq!(compiled.mechanic_id, "continuous.attached_characteristics");
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects {
                selector,
                effects: changes,
            }] if selector.permanent_types == [PermanentType::Creature]
                && selector.attached_to_source()
                && changes == &[StaticPermanentEffect::ChangeCardTypes {
                    card_types: vec![PermanentType::Creature],
                    subtype: Some("Flagbearer".to_owned()),
                    type_change: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                }]
        ));
    }

    pub(crate) fn coalition_flag_compiles_and_renders_its_flagbearer_target_requirement() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000926","name":"Generic Flagbearer Aura","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","keywords":["Enchant"],"oracle_text":"Enchant creature you control\nEnchanted creature is a Flagbearer.\nWhile an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able."}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("Flagbearer Aura");
        enchanted_creature_gets_the_flagbearer_subtype(&compiled.abilities[1]);
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            "Enchant creature you control\nEnchanted creature is a Flagbearer.\nWhile an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able."
        );
    }
}

#[cfg(test)]
pub(crate) mod roundtrip_tests {
    pub(crate) fn attached_land_and_monarch_cards_compile_and_roundtrip() {
        let ruleset = crate::default_ruleset().unwrap();
        for (index, text) in [
            "Enchant land\nEnchanted land is a 3/3 black Ooze creature. It's still a land.\nWhen enchanted land dies, return that card to its owner's hand.",
            "Enchant land\nEnchanted land is a 4/2 red Beast creature with trample. It's still a land.\nWhen enchanted land dies, return that card to its owner's hand.",
            "Enchant creature\nWhen this Aura enters, you become the monarch.\nThe monarch controls enchanted creature.\nEnchanted creature attacks each combat if able and can't attack you.",
        ].into_iter().enumerate() {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", 9370 + index),
                "name": "Generic Attached Characteristics", "layout": "normal",
                "mana_cost": "{0}", "type_line": "Enchantment — Aura",
                "oracle_text": text, "keywords": ["Enchant"],
            }).to_string();
            let compiled = crate::compile_json_line(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{text}: {error:?}"));
            match index {
                0 => super::tests::enchanted_land_becomes_a_colored_creature_and_stays_a_land(
                    &compiled.abilities[1],
                ),
                1 => super::tests::enchanted_land_can_gain_trample_with_its_creature_characteristics(
                    &compiled.abilities[1],
                ),
                _ => assert_monarch_and_combat_effects(&compiled.abilities),
            }
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence)
                .unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let pack = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        }
    }

    fn assert_monarch_and_combat_effects(abilities: &[crate::CompiledAbility]) {
        use crate::{EffectSpec, PermanentType, StaticPermanentEffect};

        for expected in [
            vec![StaticPermanentEffect::ControlByMonarch],
            vec![
                StaticPermanentEffect::RequireAttackEachCombatIfAble,
                StaticPermanentEffect::RestrictAttackOfSourceController,
            ],
        ] {
            assert!(
                abilities.iter().any(|ability| matches!(
                    ability.spec.effects.as_slice(),
                    [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                        if selector.attached_to_source()
                            && selector.permanent_types == [PermanentType::Creature]
                            && effects == &expected
                )),
                "missing compiled effects {expected:?}"
            );
        }
    }
}
