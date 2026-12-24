use crate::{AdditionalCostSpec, ReminderPolicy, RulesTextRenderer};

pub(super) fn assert_discard_cost_is_preserved_when_source_returns_to_owners_hand() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000702","name":"Generic Discarding Return Spirit","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Spirit","oracle_text":"Discard a card: Return this creature to its owner's hand.","power":"2","toughness":"2"}"#;
    let compiled =
        crate::compile_json_line(source, &crate::default_ruleset().expect("default ruleset"))
            .expect("discard-cost source return compiles");
    assert_eq!(compiled.abilities.len(), 1);

    let ability = &compiled.abilities[0].spec;
    assert_eq!(
        ability.additional_costs,
        [AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard
        )]
    );
    // Node lowering: the source moves to its owner's hand as one event.
    assert!(compiled.abilities[0].display.is_some());
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(&compiled.abilities[0]),
        [crate::compiler_drk_capability_tests::Step::Event(
            vizier_rules::ProposalKind::ZoneMove
        )]
    );
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("returner ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("returner catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        rendered.plain_text(&catalog).expect("returner rules text"),
        "Discard a card: Return this creature to its owner's hand."
    );
}
