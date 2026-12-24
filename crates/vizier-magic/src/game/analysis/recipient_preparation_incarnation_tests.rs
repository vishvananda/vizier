//! Explicit current-incarnation captures coexist with ordinary private payment.
use super::*;

fn phased_fixture(opponent: &str, kind: &str) -> Fixture {
    use crate::game::test_support::Driver;
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = |name: &str, owner, zone| crate::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card("Oubliette", PlayerId(1), ZoneKind::Hand),
        card("Fog", PlayerId(1), ZoneKind::Hand),
        card(
            if kind == "token" {
                "The Hive"
            } else {
                "Grizzly Bears"
            },
            PlayerId(1),
            ZoneKind::Battlefield,
        ),
        card("Black Lotus", PlayerId(1), ZoneKind::Battlefield),
    ];
    if kind == "copy" {
        cards.push(card("Clone", PlayerId(1), ZoneKind::Hand));
    }
    cards.extend((0..40).map(|_| card(opponent, PlayerId(2), ZoneKind::Library)));
    let mut fixture = Fixture::with_cards(pack, cards);
    let game = fixture.engine.state.root_game;
    fixture
        .engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let object = |name: &str, zone| {
        fixture
            .engine
            .objects_in(
                fixture
                    .engine
                    .location(zone, (zone == ZoneKind::Hand).then_some(PlayerId(1))),
            )
            .iter()
            .copied()
            .find(|object| {
                fixture.engine.card_definition(*object) == fixture.engine.pack.id_for_name(name)
            })
            .unwrap()
    };
    let oubliette = object("Oubliette", ZoneKind::Hand);
    let permanent = object(
        if kind == "token" {
            "The Hive"
        } else {
            "Grizzly Bears"
        },
        ZoneKind::Battlefield,
    );
    let mut driver = Driver::new();
    driver.next_command = 100;
    let clone = (kind == "copy").then(|| object("Clone", ZoneKind::Hand));
    let bear = if let Some(clone) = clone {
        driver.commit(
            &mut fixture.engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: clone },
        );
        driver.commit(&mut fixture.engine, PlayerId(1), MagicCommand::PassPriority);
        let outcome = driver.submit(
            &mut fixture.engine,
            PlayerId(2),
            MagicCommand::PassPriority,
            String::new(),
        );
        let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
            panic!("Clone choice: {outcome:?}");
        };
        let origin = fixture.engine.in_flight.as_ref().unwrap().meta.command_id.0;
        let outcome = submit(
            &mut fixture.engine,
            PlayerId(1),
            origin,
            choice.choose(permanent).unwrap(),
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "Clone: {outcome:?}"
        );
        fixture
            .engine
            .objects_in(fixture.engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| {
                fixture.engine.card_definition(*object)
                    == fixture.engine.card_pack().id_for_name("Clone")
            })
            .unwrap()
    } else if kind == "token" {
        driver.commit(
            &mut fixture.engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: permanent,
                    ability_ordinal: 0,
                },
            },
        );
        driver.resolve(&mut fixture.engine);
        fixture
            .engine
            .creatures()
            .into_iter()
            .find(|object| fixture.engine.card_definition(*object).is_none())
            .expect("The Hive's token")
    } else {
        permanent
    };
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: oubliette },
    );
    driver.pass_window(&mut fixture.engine);
    let target = fixture
        .engine
        .pending_target_decision()
        .expect("Oubliette trigger target");
    let origin = fixture.engine.in_flight.as_ref().unwrap().meta.command_id.0;
    let outcome = submit(
        &mut fixture.engine,
        PlayerId(1),
        origin,
        target.choose_single(crate::Target::Object(bear)).unwrap(),
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "target: {outcome:?}"
    );
    driver.resolve(&mut fixture.engine);
    fixture
        .engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = false;
    let lotus = fixture
        .engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|activation| activation.mana_kind == Some(ManaKind::Green.into()))
        .unwrap();
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation: lotus },
    );
    assert!(
        matches!(&fixture.engine.rules_query().object(bear).unwrap().role,
        ObjectRole::Permanent(permanent) if permanent.phased_out)
    );
    fixture
}

#[test]
fn private_payment_with_oubliette_preserves_present_information_capture() {
    for kind in ["card", "token", "copy"] {
        let mut outcomes = Vec::new();
        for hidden in ["Forest", "Mountain"] {
            let mut fixture = phased_fixture(hidden, kind);
            let view = fixture.view();
            let graph = view.recipient().graph();
            assert!(graph.snapshots.iter().any(|snapshot| {
                matches!(snapshot.incarnation, SemanticIncarnation::Present(_))
            }));
            assert_bound_captures(&fixture, &view);
            let before = fixture.engine.serialization_record();
            let request = view
                .recipient()
                .search_request(&CostFactsOnly, &[], 1, [97; 32]);
            let prepared = prepare_recipient_interactions(
                fixture.engine.card_pack(),
                &request,
                view.view(),
                PaymentPlanningLimits {
                    outcome_scope: PaymentOutcomeScope::CostBoundary,
                    ..Default::default()
                },
            )
            .expect("private ordinary payment beside Oubliette's phased creature");
            let plan = prepared
                .payments
                .into_iter()
                .find_map(|offer| offer.report.ok()?.plan)
                .expect("retained Lotus pays for Fog");
            assert_eq!(fixture.engine.serialization_record(), before);
            let payment = fixture.cast("Fog");
            let pending = fixture.view();
            let picks = vec![pending.view().payment.as_ref().unwrap().floating[0].id];
            let request = pending
                .recipient()
                .search_request(&CostFactsOnly, &[], 1, [97; 32]);
            let limits = PaymentPlanningLimits {
                outcome_scope: PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            };
            let prefix = prepare_recipient_payment_prefix(
                fixture.engine.card_pack(),
                &request,
                pending.view(),
                &picks,
                limits,
            )
            .expect("floating Lotus selected beside the phased creature");
            assert!(prefix.selected.remaining.is_empty());
            let whole = plan_recipient_payment_with_picks(
                fixture.engine.card_pack(),
                &request,
                pending.view(),
                &picks,
                limits,
            )
            .expect("whole Pay")
            .plan
            .expect("payable");
            let outcome = submit(
                &mut fixture.engine,
                PlayerId(1),
                1,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::auto_pay(),
                },
            );
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "host Pay: {outcome:?}"
            );
            assert_eq!(
                fixture.engine.player(PlayerId(1)).unwrap().life.get(),
                whole.life_after
            );
            assert_bound_captures(&fixture, &fixture.view());
            outcomes.push((view, plan.decision));
        }
        assert_eq!(outcomes[0], outcomes[1]);
    }
}

fn assert_bound_captures(fixture: &Fixture, view: &crate::PlayerView) {
    let graph = view.recipient().graph();
    let facts = RecipientPaymentFacts::from_view(
        fixture.engine.card_pack(),
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([97; 16]),
        [97; 32],
        fixture.engine.card_pack().clone(),
        graph,
        &facts,
    )
    .expect("current-incarnation root");
    let root = crate::HypotheticalPosition::new(root, 97, bindings)
        .into_semantic_position()
        .unwrap();
    let rebound = root.references(PlayerId(1)).unwrap();
    assert_eq!(rebound.snapshots, graph.snapshots);
    assert_eq!(rebound.battlefield, graph.battlefield);
    assert_eq!(rebound.effects, graph.effects);
}

#[test]
fn repeated_departed_captures_share_one_unlinked_incarnation() {
    let fixture = fixture();
    let view = fixture.view();
    let mut graph = view.recipient().graph().clone();
    let facts = RecipientPaymentFacts::from_view(
        fixture.engine.card_pack(),
        &graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
    )
    .unwrap();
    let mut capture = graph.snapshots[0].clone();
    capture.handle = SemanticSnapshotHandle(999);
    let permanent = capture.permanent.as_mut().unwrap();
    permanent.tapped = !permanent.tapped;
    graph.snapshots.push(capture);
    let mut mana = graph.players[0].mana[0].clone();
    mana.source = crate::SemanticObjectReference::Snapshot(SemanticSnapshotHandle(999));
    graph.players[0].mana.push(mana);
    let (root, _) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([97; 16]),
        [97; 32],
        fixture.engine.card_pack().clone(),
        &graph,
        &facts,
    )
    .expect("one witness with two recorded captures");
    let captures = root
        .player(PlayerId(1))
        .unwrap()
        .mana
        .iter()
        .map(|unit| {
            assert_eq!(
                RuntimeQueries::current_object(&root.rules_query(), &unit.source),
                RuntimeLookup::Unavailable
            );
            let ObjectReference::LastKnown(id) = unit.source else {
                panic!("retained source")
            };
            root.rules_query().last_known(id).unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(captures.len(), 2);
    assert_ne!(captures[0].id, captures[1].id);
    assert_eq!(captures[0].object.id, captures[1].object.id);
    assert_ne!(captures[0].object.role, captures[1].object.role);
}
