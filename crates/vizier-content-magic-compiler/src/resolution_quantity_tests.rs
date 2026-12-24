use crate::CardSource;

#[test]
fn token_counter_conversion_compiles_both_costs_and_owned_token_rules() {
    let source = include_str!("../../../fixtures/cards/token-counter-conversion.jsonl");
    for source in [
        source.to_owned(),
        source.replace("Tetravus", "Orbital Assembly").replace(
            "85255c26-4e74-4cf0-91a6-78ddba5abdc6",
            "00000000-0000-4000-8000-000000000955",
        ),
    ] {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card =
            crate::compile_oracle_fixture(&source, &ruleset).expect("complete conversion source");
        assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("pack");
        assert_eq!(crate::encode_cardpack(&pack).expect("round trip"), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id)
            .plain_text(&pack.catalog)
            .expect("render all clauses");
        let source: CardSource = serde_json::from_str(&source).expect("source");
        assert_eq!(rendered, source.oracle_text.expect("Oracle"));
        assert_eq!(
            pack.catalog
                .abilities
                .iter()
                .filter(|ability| ability.resolution_payment.is_some())
                .count(),
            2
        );
    }
}

#[test]
fn object_payment_quantities_compile_round_trip_and_render_from_typed_facts() {
    let source = include_str!("../../../fixtures/cards/object-payment-quantity.jsonl");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("object cost source");
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    assert_eq!(crate::encode_cardpack(&pack).expect("round trip"), bytes);
    let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .expect("render");
    let parsed: CardSource = serde_json::from_str(source).expect("source");
    assert_eq!(Some(rendered), parsed.oracle_text);
    let payment_index = pack
        .catalog
        .abilities
        .iter()
        .position(|ability| {
            matches!(
                ability
                    .resolution_payment
                    .as_ref()
                    .map(|payment| &payment.cost),
                Some(crate::ResolutionPaymentCost::MoveSelectedPermanents { .. })
            )
        })
        .expect("object cost");
    for destination in [
        crate::AbilityZone::Battlefield,
        crate::AbilityZone::Stack,
        crate::AbilityZone::Any,
    ] {
        let mut invalid = pack.catalog.clone();
        let crate::ResolutionPaymentCost::MoveSelectedPermanents {
            destination: value, ..
        } = &mut invalid.abilities[payment_index]
            .resolution_payment
            .as_mut()
            .expect("cost")
            .cost
        else {
            panic!("cost");
        };
        *value = destination;
        assert!(crate::validate::catalog_ability_shapes(&invalid).is_err());
    }
    for unsupported in [
        "tokens created by another permanent",
        "creatures created with this artifact",
        "tokens created with target artifact",
    ] {
        assert!(
            crate::compile_oracle_fixture(
                &source.replace("tokens created with this artifact", unsupported),
                &ruleset
            )
            .is_err()
        );
    }
}

#[test]
fn counter_rewards_compile_from_typed_clause_parts_and_render_the_bound_amount() {
    let source = include_str!("../../../fixtures/cards/counter-payment-reward.jsonl");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("counter reward clauses");
    let evidence = crate::draft_evidence(&[card]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&bytes).expect("pack");
    assert_eq!(crate::encode_cardpack(&pack).expect("round trip"), bytes);
    let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .expect("render");
    let source: CardSource = serde_json::from_str(source).expect("source");
    assert_eq!(Some(rendered), source.oracle_text);
}
