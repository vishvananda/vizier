//! Printed keyword procedures retain real registrations and existing frame policy.
use crate::compile_oracle_fixture;
use crate::{CompiledCard, default_ruleset};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000084", "name": "Keyword Probe",
        "layout": "normal", "type_line": "Creature — Elemental", "mana_cost": "{5}",
        "power": "2", "toughness": "2", "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}
fn compile(text: &str, keywords: &[&str]) -> CompiledCard {
    compile_oracle_fixture(&source(text, keywords), &default_ruleset().unwrap())
        .unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

#[test]
fn printed_keyword_procedures_bind_typed_programs_and_evidence() {
    use vizier_rules::{ActionKind, Operation};
    for (text, keyword) in [
        ("Evoke {1}{G}", "Evoke"),
        ("Evoke—Exile a green card from your hand.", "Evoke"),
        ("Madness {2}{B}", "Madness"),
        ("Suspend 3—{U}", "Suspend"),
        ("Warp {3}", "Warp"),
    ] {
        let card = compile(text, &[keyword]);
        assert!(!card.abilities.is_empty());
        assert!(
            card.abilities
                .iter()
                .any(|ability| ability.face_index == 0 && ability.ordinal == 0)
        );
        let has_action = |kind| {
            card.abilities.iter().any(|ability| {
                ability.program.operations.iter().any(|op| {
                    matches!(op,
            Operation::ApplyAction { kind: actual, .. } if *actual == kind)
                })
            })
        };
        match keyword {
            "Evoke" => {
                assert!(has_action(ActionKind::SacrificeObject));
                assert!(card.abilities.iter().any(|ability| {
                    ability.spec.trigger.as_ref().is_some_and(|trigger| {
                        trigger.intervening_condition
                            == Some(crate::TriggerConditionSpec::SourceWasEvoked)
                    })
                }));
            }
            "Madness" => assert!(has_action(ActionKind::MadnessChoice)),
            "Suspend" => {
                assert!(card.abilities.iter().any(|ability| {
                    ability.program.operations.iter().any(|op| {
                        matches!(
                            op,
                            Operation::ProposeEvent {
                                kind: vizier_rules::ProposalKind::CounterChange,
                                ..
                            }
                        )
                    })
                }));
            }
            "Warp" => assert!(has_action(ActionKind::WarpExileSource)),
            _ => unreachable!(),
        }
        let rules = default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let mut changed = card.clone();
        changed.abilities[0].program.operations.clear();
        crate::draft_evidence(&[card]).unwrap();
        assert!(crate::draft_evidence(&[changed]).is_err());
    }
}

#[test]
fn keyword_slots_keep_distinct_costs_and_duplicate_diagnostics() {
    let card = compile(
        "Evoke {1}{G}\nMadness {2}{B}\nSuspend 3—{U}",
        &["Evoke", "Madness", "Suspend"],
    );
    let face = &card.card.faces[0];
    assert_eq!(
        face.evoke_cost.as_ref().unwrap().symbols,
        [
            crate::ManaSymbol::Generic(1),
            crate::ManaSymbol::Kind(crate::ManaKind::Green)
        ]
    );
    assert_eq!(
        face.madness_cost.as_ref().unwrap().symbols,
        [
            crate::ManaSymbol::Generic(2),
            crate::ManaSymbol::Kind(crate::ManaKind::Black)
        ]
    );
    let suspend = face.suspend.as_ref().unwrap();
    assert_eq!(suspend.time_counters, 3);
    assert_eq!(
        suspend.mana_cost.symbols,
        [crate::ManaSymbol::Kind(crate::ManaKind::Blue)]
    );
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::SacrificeObject,
                    ..
                }
            ))
        )
    );
    for (text, keyword) in [
        ("Evoke {G}", "Evoke"),
        ("Madness {B}", "Madness"),
        ("Suspend 2—{U}", "Suspend"),
    ] {
        let repeated = format!("{text}\n{text}");
        compile_oracle_fixture(&source(&repeated, &[keyword]), &default_ruleset().unwrap())
            .expect_err("duplicate printed procedure");
    }
    for text in [
        "Evoke—Exile a colorless card from your hand.",
        "Evoke—Exile a green card from your hand, pay 2 life.",
        "Madness {B}, pay 3 life",
        "Suspend 3—{U}, draw a card",
        "Warp {X}",
    ] {
        assert!(
            compile_oracle_fixture(&source(text, &[]), &default_ruleset().unwrap()).is_err(),
            "{text}"
        );
    }
}

#[test]
fn warp_permission_and_generated_companion_keep_typed_behavior() {
    let text = format!(
        "{}\nWarp—{{B}}, Pay 2 life.",
        crate::compiler_warp::GRAVEYARD
    );
    let card = compile(&text, &["Warp"]);
    let printed = card
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "warp" && ability.spec.activation.is_some())
        .unwrap();
    assert_eq!(printed.ordinal, 1);
    assert_eq!(
        printed.spec.activation.as_ref().unwrap().active_zones,
        Some(vec![
            crate::AbilityZone::Hand,
            crate::AbilityZone::Graveyard
        ])
    );
    assert!(matches!(
        printed.spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::PayLife(
            crate::NumberExpr::Constant(2)
        )]
    ));
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::WarpExileSource,
                    ..
                }
            ))
        )
    );
    let hand_only = compile("Warp—{B}, Pay 2 life.", &["Warp"]);
    let activation = hand_only
        .abilities
        .iter()
        .find_map(|ability| ability.spec.activation.as_ref())
        .unwrap();
    assert_eq!(
        activation.active_zones,
        Some(vec![crate::AbilityZone::Hand])
    );
}

#[test]
fn structured_keyword_procedures_keep_unparsed_origins() {
    for (text, keyword) in [("Evoke {G}", "Evoke"), ("Madness {B}", "Madness")] {
        let card = crate::compile_structured_card(
            serde_json::from_str(&source(text, &[keyword])).unwrap(),
            &[],
            &default_ruleset().unwrap(),
        )
        .unwrap();
        assert!(!card.abilities.is_empty());
        assert!(card.abilities.iter().all(|a| a.syntax_origin.is_none()));
    }
}

#[test]
fn station_printed_keywords_keep_threshold_and_animation() {
    let text = "Station\n2+ | Flying, haste";
    let mut value: serde_json::Value = serde_json::from_str(&source(text, &["Station"])).unwrap();
    value["type_line"] = "Artifact — Spacecraft".into();
    let card = compile_oracle_fixture(&value.to_string(), &default_ruleset().unwrap()).unwrap();
    assert_eq!(card.abilities.len(), 3);
    let [station, animation, grants] = card.abilities.as_slice() else {
        panic!("expected station and two contributions");
    };
    assert!(station.static_condition.is_none());
    for stage in [animation, grants] {
        assert_eq!(
            stage.static_condition,
            Some(crate::EffectCondition::SourceCounterCountAtLeast {
                counter: crate::CounterKind::Charge,
                count: 2,
            })
        );
    }
    assert_eq!(
        grants.keywords,
        [crate::GrantedKeyword::Flying, crate::GrantedKeyword::Haste]
    );
}
