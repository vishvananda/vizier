use std::fmt::Write;

fn source(text: &str) -> String {
    let mut keywords = Vec::new();
    if text.lines().any(|line| line.starts_with("Saddle")) {
        keywords.push("Saddle");
    }
    if text.contains("Treasure token") {
        keywords.push("Treasure");
    }
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000005add", "name": "Generic Mount",
        "layout": "normal", "type_line": "Creature — Mount", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}

#[test]
pub(crate) fn thresholds_timing_observation_and_artifact_roundtrip() {
    for threshold in [0, 1, 3, 65535] {
        for reminder in [false, true] {
            let plain = format!(
                "Whenever this creature attacks while saddled, create a Treasure token.\nSaddle {threshold}"
            );
            let mut text = plain.clone();
            if reminder {
                text = text.replace("Treasure token.", "Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")");
                write!(text, " (Tap any number of other creatures you control with total power {threshold} or more: This Mount becomes saddled until end of turn. Saddle only as a sorcery.)").unwrap();
            }
            let source = source(&text);
            let rules = crate::default_ruleset().unwrap();
            let card = crate::compile_oracle_fixture(&source, &rules)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&artifact).unwrap();
            let activated = loaded
                .catalog
                .abilities
                .iter()
                .find(|a| {
                    a.additional_costs.iter().any(|cost| {
                        matches!(
                            cost,
                            vizier_content_magic::AdditionalCostDefinition::TapCreaturesTotalPower { .. }
                        )
                    })
                })
                .unwrap();
            assert_eq!(
                activated.additional_costs,
                [
                    vizier_content_magic::AdditionalCostDefinition::TapCreaturesTotalPower {
                        minimum_power: threshold,
                        exclude_source: true
                    }
                ]
            );
            assert_eq!(
                activated.activation.as_ref().unwrap().timing,
                crate::ActivationTiming::Sorcery
            );
            let trigger = loaded
                .catalog
                .abilities
                .iter()
                .find_map(|a| a.trigger.as_ref())
                .unwrap();
            assert_eq!(
                trigger.observation_condition,
                Some(vizier_content_magic::TriggerObservationCondition::SourceSaddled)
            );
            assert!(trigger.intervening_condition.is_none());
            vizier_content_magic::validate_rules_text_coverage(&loaded.catalog).unwrap();
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let rendered = report.plain_text(&loaded.catalog).unwrap();
            if reminder {
                assert_eq!(
                    crate::normalize_oracle_for_comparison(&rendered, &[]).unwrap(),
                    crate::normalize_oracle_for_comparison(&plain, &[]).unwrap()
                );
            } else {
                assert_eq!(rendered, plain);
            }

            assert_eq!(
                vizier_content_magic::encode_cardpack(&loaded).unwrap(),
                artifact
            );
        }
    }
}

#[test]
pub(crate) fn malformed_thresholds_are_refused_and_attack_observation_is_preserved() {
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Saddle",
        "Saddle -1",
        "Saddle 65536",
        "Saddle 1 extra",
        "Saddle +1",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(text), &rules).is_err(),
            "{text}"
        );
    }
    let ordinary = source("Whenever this creature attacks, it gets +1/+1 until end of turn.");
    let compiled = crate::compile_oracle_fixture(&ordinary, &rules).expect("ordinary attack");
    assert!(
        compiled.abilities[0]
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .observation_condition
            .is_none()
    );

    let observed =
        source("Whenever this creature attacks while saddled, it gets +1/+1 until end of turn.");
    let compiled = crate::compile_oracle_fixture(&observed, &rules).expect("saddled attack");
    assert_eq!(
        compiled.abilities[0]
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .observation_condition,
        Some(crate::TriggerObservationCondition::SourceSaddled)
    );
}
