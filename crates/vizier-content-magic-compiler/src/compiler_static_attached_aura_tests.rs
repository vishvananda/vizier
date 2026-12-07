pub(crate) fn assert_support() {
    attached_aura_artifacts_and_text_round_trip();
}

use crate::{AbilityAst, EffectSpec, PermanentType, StaticPermanentEffect, StaticRuleEffect};

fn attached_aura_artifacts_and_text_round_trip() {
    assert_eq!(
        crate::rules_text::characteristic_subtype_tag("Giant"),
        Some(19)
    );
    let ruleset = crate::default_ruleset().unwrap();
    for (enchant, clause) in [
        (
            "creature",
            "Enchanted creature has base power and toughness 9/10 and has indestructible.",
        ),
        (
            "creature",
            "Enchanted creature can block only creatures with flying.",
        ),
        ("creature", "Enchanted creature has ward {2}."),
        (
            "Mountain",
            "Enchanted Mountain is a 7/7 red Giant creature with haste. It's still a land.",
        ),
        (
            "Island",
            "Enchanted Island is a 3/4 green Treefolk creature with haste. It's still a land.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a32",
            "name": "Generic Attached Static Aura", "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": format!("Enchant {enchant}\n{clause}")
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        match &compiled.abilities[1].ast {
            AbilityAst::StaticEffects { effects, .. } => {
                let [EffectSpec::StaticSelectedPermanentEffects { selector, effects }] =
                    effects.as_slice()
                else {
                    panic!("selected characteristic effects for {clause}");
                };
                assert!(selector.attached_to_source());
                if enchant == "creature" {
                    assert_eq!(selector.permanent_types, [PermanentType::Creature]);
                    assert_eq!(
                        effects,
                        &[
                            StaticPermanentEffect::SetBasePowerToughness {
                                power: 9,
                                toughness: 10,
                            },
                            StaticPermanentEffect::GrantKeyword(
                                crate::GrantedKeyword::Indestructible
                            ),
                        ]
                    );
                } else {
                    assert_eq!(selector.permanent_types, [PermanentType::Land]);
                    assert_eq!(selector.subtypes, [enchant]);
                    assert!(effects.iter().any(|effect| matches!(
                        effect,
                        StaticPermanentEffect::ChangeCardTypes {
                            card_types,
                            type_change: crate::CardTypeChangeMode::RetainExisting,
                            ..
                        } if card_types == &[PermanentType::Creature]
                    )));
                }
            }
            AbilityAst::StaticGrantAbility {
                selector, granted, ..
            } => {
                assert!(selector.attached_to_source());
                if clause.contains("ward") {
                    assert!(matches!(
                        granted.as_ref(),
                        AbilityAst::TriggeredEffects { effects, trigger, .. }
                            if effects == &[EffectSpec::CounterTarget(crate::EffectRecipient::Target)]
                                && trigger.event == crate::TriggerEventKind::BecomesTarget
                                && trigger.resolution_payment.is_some()
                    ));
                } else {
                    assert!(matches!(
                        granted.as_ref(),
                        AbilityAst::StaticEffects { effects, .. }
                            if effects == &[EffectSpec::StaticEffectDiscardMayTopdeck(
                                StaticRuleEffect::CanBlockOnlyFlying,
                            )]
                    ));
                }
            }
            other => panic!("expected static attached ability for {clause}, got {other:?}"),
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{clause}: {:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        assert_eq!(rendered, format!("Enchant {enchant}\n{clause}"));
    }
}
