use crate::*;

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000d2b0",
        "name": "Generic Source Modifier", "layout": "normal",
        "mana_cost": "{2}", "type_line": "Creature", "power": "2", "toughness": "4",
        "oracle_text": text,
    })
    .to_string()
}

pub(crate) fn ordinary_costs_preserve_source_modifier_and_round_trip() {
    let ruleset = default_ruleset().unwrap();
    for (cost, power, toughness, symbols, taps) in [
        ("{T}", 3, 3, vec![], true),
        ("{T}", 0, 4, vec![], true),
        (
            "{U/B}",
            1,
            1,
            vec![ManaSymbol::Hybrid(ManaKind::Blue, ManaKind::Black)],
            false,
        ),
        (
            "{W/U}",
            0,
            1,
            vec![ManaSymbol::Hybrid(ManaKind::White, ManaKind::Blue)],
            false,
        ),
        (
            "{B/R}",
            1,
            0,
            vec![ManaSymbol::Hybrid(ManaKind::Black, ManaKind::Red)],
            false,
        ),
        (
            "{R/W}",
            1,
            0,
            vec![ManaSymbol::Hybrid(ManaKind::Red, ManaKind::White)],
            false,
        ),
        ("{S}", 1, 1, vec![ManaSymbol::Snow], false),
        (
            "{1}{G}, {T}",
            -1,
            2,
            vec![ManaSymbol::Generic(1), ManaSymbol::Kind(ManaKind::Green)],
            true,
        ),
        ("{0}", 1, -1, vec![], false),
    ] {
        let text = format!("{cost}: This creature gets {power:+}/{toughness:+} until end of turn.");
        let json = source(&text);
        let compiled = crate::compile_oracle_fixture(&json, &ruleset).expect(&text);
        let spec = &compiled.abilities[0].spec;
        let activation = spec.activation.as_ref().unwrap();
        assert_eq!(activation.mana_cost.as_ref().unwrap().symbols, symbols);
        assert_eq!(activation.taps_source, taps);
        assert!(!activation.mana_ability);
        assert!(spec.targets.is_empty());
        // Node lowering: the source's change until end of turn.
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(&compiled.abilities[0]),
            [
                crate::compiler_drk_capability_tests::Step::Int(power),
                crate::compiler_drk_capability_tests::Step::Int(toughness),
                crate::compiler_drk_capability_tests::Step::Action(
                    vizier_rules::ActionKind::CreateContinuousEffect
                ),
            ]
        );
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(
                    op,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateContinuousEffect,
                        ..
                    }
                ))
        );
        assert!(
            !compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::NativeCall { .. }))
        );
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence).unwrap();
        let pack = load_cardpack(&bytes).unwrap();
        catalog_ability_shapes(&pack.catalog).expect("source-blind decode");
        let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
    }
}

pub(crate) fn invalid_mana_symbols_are_refused() {
    for cost in ["{W/W}", "{C/U}", "{3/B}", "{U/B/R}"] {
        assert!(
            crate::compile_oracle_fixture(
                &source(&format!(
                    "{cost}: This creature gets +1/+1 until end of turn."
                )),
                &default_ruleset().unwrap()
            )
            .is_err(),
            "{cost}"
        );
    }
}

pub(crate) fn additional_cost_and_identity_do_not_change_the_rule() {
    let ruleset = default_ruleset().unwrap();
    let text = "{G}, Sacrifice a land: This creature gets +1/+1 until end of turn.";
    let compiled = crate::compile_oracle_fixture(&source(text), &ruleset).unwrap();
    assert!(!compiled.abilities[0].spec.additional_costs.is_empty());
    let mut renamed: serde_json::Value = serde_json::from_str(&source(text)).unwrap();
    renamed["name"] = "Independent Modifier".into();
    renamed["oracle_id"] = "00000000-0000-4000-8000-00000000d2b1".into();
    let other = crate::compile_oracle_fixture(&renamed.to_string(), &ruleset).unwrap();
    assert_eq!(compiled.abilities[0].spec, other.abilities[0].spec);
    assert_eq!(compiled.abilities[0].program, other.abilities[0].program);
}
