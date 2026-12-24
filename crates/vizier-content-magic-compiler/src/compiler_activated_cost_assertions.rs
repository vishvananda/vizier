use super::*;

/// Only the "any upkeep step" wording drops the controller restriction; the
/// shared route still carries the counter, the target and the sacrifice cost.
pub(super) fn any_upkeep_counter_compiles_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000328","name":"Generic Armory","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{2}, Sacrifice a land: Put a +2/+2 counter on target creature. Activate only during any upkeep step."}"#,
        &ruleset,
    )
    .expect("additional-sacrifice +2/+2 counter");
    assert!(
        compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| {
                activation.timing
                    == crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, false)
            })
    );
    // Node lowering: the program puts one counter on the target.
    assert!(compiled.abilities[0].display.is_some());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled.abilities[0]),
        [
            crate::compiler_drk_capability_tests::Step::Int(1),
            crate::compiler_drk_capability_tests::Step::Int(
                crate::CounterKind::PlusTwoPlusTwo.runtime_tag()
            ),
            crate::compiler_drk_capability_tests::Step::Event(
                vizier_rules::ProposalKind::CounterChange
            ),
        ]
    );
    assert!(matches!(
        compiled.abilities[0].spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Sacrifice(_)]
    ));
}

pub(super) fn source_sacrificing_targeted_damage_preserves_costs() {
    let ruleset = default_ruleset().unwrap();
    let canonical = crate::compile_oracle_fixture(AEOLIPILE_SOURCE, &ruleset).unwrap();
    for identity in [878, 879] {
        let control = crate::compile_oracle_fixture(
            &activation_cost_source(
                "{1}, {T}",
                "This artifact deals 2 damage to any target.",
                identity,
            ),
            &ruleset,
        )
        .unwrap();
        for subject in ["It", "This artifact"] {
            let source = activation_cost_source(
                "{1}, {T}, Sacrifice this artifact",
                &format!("{subject} deals 2 damage to any target."),
                identity,
            );
            let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            let ability = &card.abilities[0];
            assert_eq!(ability.spec, canonical.abilities[0].spec);
            assert_eq!(ability.program, canonical.abilities[0].program);
            let mut expected = control.abilities[0].spec.clone();
            expected.activation.as_mut().unwrap().source_disposition =
                crate::ActivationSourceDisposition::Sacrifice;
            assert_eq!(ability.spec, expected);
            let cost = ability.spec.activation.as_ref().unwrap();
            assert!(cost.taps_source);
            assert_eq!(
                cost.mana_cost,
                Some(crate::ManaCostExpr {
                    symbols: vec![crate::ManaSymbol::Generic(1)]
                })
            );
            assert_eq!(cost.source_counter_cost, None);
            assert!(ability.spec.additional_costs.is_empty());
            assert_eq!(
                ability.spec.targets,
                vec![crate::TargetSpec {
                    count_binding: crate::TargetCountBinding::Fixed,
                    minimum: 1,
                    maximum: 1,
                    distinct: true,
                    predicate: TargetSpecPredicate::Any,
                    chooser: crate::TargetChooser::AbilityController
                }]
            );
            // Node lowering: the source deals 2 damage as one event.
            assert_eq!(
                crate::compiler_drk_capability_tests::steps(ability),
                [
                    crate::compiler_drk_capability_tests::Step::Int(2),
                    crate::compiler_drk_capability_tests::Step::Event(
                        vizier_rules::ProposalKind::Damage
                    ),
                ]
            );
            assert_eq!(ability.program, control.abilities[0].program);
        }
    }
}

pub(super) fn activation_step_windows_compose_with_effects_costs_and_tracking() {
    crate::compiler_boast_tests::boast_costs_effects_rendering_and_codec_round_trip();
    crate::compiler_boast_tests::boast_reminder_multiple_abilities_and_near_misses();
    crate::compiler_exhaust_tests::exhaust_costs_effects_rendering_and_codec_round_trip();
    crate::compiler_exhaust_tests::exhaust_reminder_multiple_abilities_and_near_misses();

    let ruleset = default_ruleset().expect("ruleset");
    for (type_line, text, timing, tracking) in [
        (
            "Land",
            "{T}: This land deals 2 damage to target attacking creature. Activate only during the end of combat step.",
            ActivationTiming::during_step(TriggerStep::EndOfCombat, false),
            ActivationTracking::None,
        ),
        (
            "Artifact",
            "{T}: Draw a card. Activate only during your upkeep and only once each turn.",
            ActivationTiming::during_step(TriggerStep::Upkeep, true),
            ActivationTracking::OnceEachTurn,
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000327",
            "name": "Generic Step Activation",
            "layout": "normal",
            "type_line": type_line,
            "oracle_text": text,
        })
        .to_string();
        let compiled = compile_json_line(&source, &ruleset).expect("step window");
        let activation = compiled.abilities[0]
            .spec
            .activation
            .as_ref()
            .expect("activation");
        assert_eq!(activation.timing, timing);
        assert_eq!(activation.tracking, tracking);
        assert!(activation.taps_source);
    }
    let twice_each_turn = compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000330","name":"Generic Twice Activation","layout":"normal","mana_cost":"{B}","type_line":"Creature — Bat","oracle_text":"{B}: This creature gets +1/+0 until end of turn. Activate no more than twice each turn.","power":"0","toughness":"1"}"#,
        &ruleset,
    )
    .expect("twice-each-turn activation");
    assert_eq!(
        twice_each_turn.abilities[0]
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .tracking,
        ActivationTracking::AtMostEachTurn(2)
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&twice_each_turn))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![twice_each_turn], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("twice-each-turn rules text");
    assert_eq!(
        rendered,
        "{B}: This creature gets +1/+0 until end of turn. Activate no more than twice each turn."
    );
    crate::compiler_ice_proofs::assert_musician_grant();
    crate::compiler_ice_proofs::assert_mesmeric_discard();
    crate::compiler_ice_proofs::assert_dreams_return();
    crate::compiler_ice_proofs::assert_ice_cards_render();
    crate::compiler_ice_proofs::assert_assigned_ice_cards_compile_from_oracle_text();
}
pub(crate) const AEOLIPILE_SOURCE: &str = r#"{"oracle_id":"0897adea-2759-40e8-a05a-c722473e1cf3","name":"Aeolipile","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}, Sacrifice this artifact: It deals 2 damage to any target."}"#;

pub(super) fn nature_s_kiss_cost_exiles_only_the_graveyards_top_card() {
    use crate::{AdditionalCostExtension, AdditionalCostSpec};

    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001364","name":"Generic Nature's Kiss","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment — Aura","keywords":["Enchant"],"oracle_text":"Enchant creature\n{1}, Exile the top card of your graveyard: Enchanted creature gets +1/+1 until end of turn."}"#;
    let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("typed top-graveyard cost");
    let ability = &compiled.abilities[1];
    assert_eq!(
        ability.spec.additional_costs,
        [AdditionalCostSpec::Extension(
            AdditionalCostExtension::ExileTopCardOfYourGraveyard,
        )]
    );
}
