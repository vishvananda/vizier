use crate::game::analysis::recipient_payment_prefix_tests::Fixture;
use crate::game::test_support::Driver;
use crate::state::{VariableId, ZoneKind};
use crate::{
    MagicCommand, MagicOutcome, SimulationAction, SimulationActionKind, Target, VariableSelection,
};
use vizier_core::PlayerId;

#[test]
fn power_sink_x_one_quotes_island_and_plains_before_targets() {
    super::ravenous_tests::directed_attack_views_roundtrip_both_targets_and_captured_pair();
    let pack = crate::CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .unwrap();
    let cards = [
        ("Power Sink", 1, ZoneKind::Hand),
        ("Island", 1, ZoneKind::Battlefield),
        ("Plains", 1, ZoneKind::Battlefield),
        ("Black Lotus", 1, ZoneKind::Hand),
    ]
    .map(|(name, owner, zone)| crate::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: PlayerId(owner),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    });
    let mut fixture = Fixture::with_cards(pack, cards.to_vec());
    let mut driver = Driver::new();
    let lotus = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|object| {
            fixture.engine.card_definition(*object)
                == fixture.engine.pack.id_for_name("Black Lotus")
        })
        .unwrap();
    // Keeping priority after this zero-cost spell provides a legal stack target.
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: lotus },
    );
    let lotus = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Stack, None))[0];
    let sink = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let MagicOutcome::SuspendedVariables(choice) = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: sink },
        String::new(),
    ) else {
        panic!("Power Sink X")
    };
    let view = fixture.view();
    let prefix = [SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::ChooseVariables(vec![(VariableId(0), 1_i64.into())]),
    }];
    let prepared = crate::prepare_recipient_interactions(
        &fixture.engine.pack,
        &view
            .recipient()
            .search_request(&fixture.decks, &prefix, 1, [6; 32]),
        view.view(),
        crate::PaymentPlanningLimits {
            outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .unwrap();
    let expected = prepared.payments[0]
        .comparison_key
        .expect("Power Sink X=1 comparison");
    let SimulationActionKind::Pay(selection) = &prepared.payments[0]
        .report
        .as_ref()
        .unwrap()
        .plan
        .as_ref()
        .unwrap()
        .decision
        .steps[0]
        .kind
    else {
        panic!("whole payment")
    };
    assert_eq!(selection.sources.len(), 2);
    let outcome = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        choice.choose(VariableId(0), 1_i64.into()).unwrap(),
        String::new(),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("spell target: {outcome:?}")
    };
    let outcome = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        targets.choose_single(Target::Object(lotus)).unwrap(),
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let view = fixture.view();
    let prepared = crate::prepare_recipient_interactions(
        &fixture.engine.pack,
        &view
            .recipient()
            .search_request(&fixture.decks, &[], 1, [6; 32]),
        view.view(),
        crate::PaymentPlanningLimits {
            outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(prepared.payments[0].comparison_key, Some(expected));
}

#[test]
fn selected_x_quote_matches_actual_payment_and_does_not_mutate_the_game() {
    super::ravenous_tests::ravenous_views_roundtrip_casting_x_payment_entry_and_draw();
    let mut fixture = Fixture::new(&["Disintegrate"], &["Mountain", "Forest"]);
    let mut driver = Driver::new();
    let object = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let MagicOutcome::SuspendedVariables(request) = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("X choice")
    };
    let view = fixture.view();
    let revision = fixture.engine.state.revision;
    let quote = |value: i64| {
        let prefix = [SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::ChooseVariables(vec![(VariableId(0), value.into())]),
        }];
        let prepared = crate::prepare_recipient_interactions(
            &fixture.engine.pack,
            &view
                .recipient()
                .search_request(&fixture.decks, &prefix, 1, [6; 32]),
            view.view(),
            crate::PaymentPlanningLimits {
                outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .unwrap();
        prepared.payments[0].comparison_key.expect("complete quote")
    };
    let zero = quote(0_i64);
    let one = quote(1_i64);
    assert_ne!(zero, one);
    assert_eq!(fixture.engine.state.revision, revision);
    let outcome = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ChooseVariables {
            decision_id: request.id,
            decision_revision: request.expected_revision,
            variables: vec![VariableSelection {
                variable: VariableId(0),
                value: 1_i64.into(),
            }],
        },
        String::new(),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("target choice: {outcome:?}")
    };
    let outcome = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        targets.choose_single(Target::Player(PlayerId(2))).unwrap(),
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let view = fixture.view();
    let prepared = crate::prepare_recipient_interactions(
        &fixture.engine.pack,
        &view
            .recipient()
            .search_request(&fixture.decks, &[], 1, [6; 32]),
        view.view(),
        crate::PaymentPlanningLimits {
            outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(prepared.payments[0].comparison_key, Some(one));
}
