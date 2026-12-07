//! A staged spell's private difference payment uses the observed live resolver.
use super::*;

fn difference_fixture(hidden: &str) -> Fixture {
    use crate::game::test_support::Driver;
    let pack = difference_pack();
    let card = |name: &str, owner, zone| crate::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card("Transmute Artifact", PlayerId(1), ZoneKind::Hand),
        card("Sol Ring", PlayerId(1), ZoneKind::Battlefield),
        card("The Hive", PlayerId(1), ZoneKind::Library),
    ];
    cards.extend((0..4).map(|_| card("Forest", PlayerId(1), ZoneKind::Battlefield)));
    for owner in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..40).map(|_| card(hidden, owner, ZoneKind::Library)));
    }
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
    let spell = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    driver.next_command = 100;
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
    );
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
    driver.commit(&mut fixture.engine, PlayerId(1), MagicCommand::PassPriority);
    let outcome = driver.submit(
        &mut fixture.engine,
        PlayerId(2),
        MagicCommand::PassPriority,
        String::new(),
    );
    let MagicOutcome::SuspendedObjectChoice(sacrifice) = outcome else {
        panic!("sacrifice: {outcome:?}");
    };
    let origin = fixture.engine.in_flight.as_ref().unwrap().meta.command_id.0;
    let outcome = submit(
        &mut fixture.engine,
        PlayerId(1),
        origin,
        sacrifice.choose(sacrifice.candidates[0]).unwrap(),
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "sacrifice: {outcome:?}"
    );
    let search = fixture
        .engine
        .pending_object_choice_decision()
        .expect("artifact search");
    assert_eq!(search.candidates.len(), 1);
    let outcome = submit(
        &mut fixture.engine,
        PlayerId(1),
        origin,
        search.choose(search.candidates[0]).unwrap(),
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "search: {outcome:?}"
    );
    assert!(fixture.engine.pending_payment().is_some());
    fixture
}

fn difference_pack() -> CardPack {
    const SOURCE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/supported-playtest.jsonl"
    ));
    const NAMES: [&str; 5] = [
        "Transmute Artifact",
        "Sol Ring",
        "The Hive",
        "Forest",
        "Mountain",
    ];
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        let source = SOURCE
            .lines()
            .filter(|line| {
                let card: serde_json::Value = serde_json::from_str(line).expect("playtest source");
                card["name"]
                    .as_str()
                    .is_some_and(|name| NAMES.contains(&name))
            })
            .collect::<Vec<_>>()
            .join("\n");
        CardPack::from_json_lines(&source).expect("staged sacrifice and search pack")
    })
    .clone()
}

#[test]
fn private_transmute_difference_payment_keeps_live_resolver_and_sacrifice() {
    let mut results = Vec::new();
    for hidden in ["Forest", "Mountain"] {
        let mut fixture = difference_fixture(hidden);
        let (view, mut projection) = fixture.view_with_projection();
        let graph = view.recipient().graph();
        let opponent = fixture
            .engine
            .semantic_reference_graph(PlayerId(2))
            .unwrap();
        assert!(opponent.is_private_wait_for(PlayerId(2)));
        assert!(opponent.visible_library.is_empty());
        assert!(opponent.pending_payment.is_none());
        let [selected] = graph.visible_library.as_slice() else {
            panic!("expected one positioned search selection");
        };
        assert_eq!(selected.owner, PlayerId(1));
        assert_eq!(
            Some(selected.definition),
            fixture.engine.card_pack().id_for_name("The Hive")
        );
        assert!(matches!(
            graph.resolving,
            Some(crate::SemanticResolvingReference::Object(
                crate::SemanticObjectReference::Present(_)
            ))
        ));
        assert!(
            graph
                .snapshots
                .iter()
                .any(|row| row.representation.card_definition()
                    == fixture.engine.card_pack().id_for_name("Sol Ring"))
        );
        let before = fixture.engine.serialization_record();
        let request = view
            .recipient()
            .search_request(&CostFactsOnly, &[], 1, [97; 32]);
        let limits = PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        };
        let facts = RecipientPaymentFacts::from_view(
            fixture.engine.card_pack(),
            graph,
            view.recipient().knowledge(),
            view.recipient().rights(),
        )
        .unwrap();
        let (mut native_root, _) = MagicEngine::from_payment_facts_with_bindings(
            MatchId([97; 16]),
            [97; 32],
            fixture.engine.card_pack().clone(),
            graph,
            &facts,
        )
        .unwrap();
        let root_payment = native_root.pending_payment().unwrap();
        let root_origin = native_root.in_flight.as_ref().unwrap().meta.command_id.0;
        let raw = submit(
            &mut native_root,
            PlayerId(1),
            root_origin,
            MagicCommand::ChoosePayment {
                decision_id: root_payment.id,
                decision_revision: root_payment.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(matches!(
            raw,
            MagicOutcome::Faulted(crate::EngineFault::ProgramEvaluation)
        ));
        let prepared = prepare_recipient_interactions(
            fixture.engine.card_pack(),
            &request,
            view.view(),
            limits,
        )
        .expect("private staged spell payment");
        let plan = prepared
            .payments
            .iter()
            .find_map(|offer| offer.report.as_ref().ok()?.plan.clone());
        let picks = view
            .view()
            .payment
            .as_ref()
            .unwrap()
            .sources
            .iter()
            .map(|offer| offer.id)
            .collect::<Vec<_>>();
        assert_eq!(picks.len(), 4);
        let prefix = prepare_recipient_payment_prefix(
            fixture.engine.card_pack(),
            &request,
            view.view(),
            &picks,
            limits,
        )
        .expect("four Forests pay the difference");
        assert!(prefix.selected.remaining.is_empty());
        let whole = plan_recipient_payment_with_picks(
            fixture.engine.card_pack(),
            &request,
            view.view(),
            &picks,
            limits,
        )
        .expect("whole Pay")
        .plan
        .expect("payable");
        let plan = plan.expect("payable prepared plan");
        assert_eq!(whole.life_after, plan.life_after);
        assert_eq!(fixture.engine.serialization_record(), before);
        let bounded = plan_recipient_payment_with_picks(
            fixture.engine.card_pack(),
            &request,
            view.view(),
            &picks,
            PaymentPlanningLimits {
                work_per_transition: 1,
                ..limits
            },
        )
        .expect("small budget is a bounded incomplete quote");
        assert!(bounded.plan.is_none() && bounded.truncated);
        assert_eq!(fixture.engine.serialization_record(), before);
        let (meta, command) = fixture
            .engine
            .player_view_dispatch(
                &mut projection,
                &whole.decision.steps[0],
                vizier_core::ActorId(1),
                vizier_core::ClientCommandId(1000),
            )
            .expect("issued whole Pay");
        let outcome = fixture.engine.submit(meta, command);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "host Pay: {outcome:?}"
        );
        assert_eq!(
            fixture.engine.player(PlayerId(1)).unwrap().life.get(),
            whole.life_after
        );
        assert!(
            fixture
                .engine
                .objects_in(fixture.engine.location(ZoneKind::Battlefield, None))
                .iter()
                .any(|object| fixture.engine.card_definition(*object)
                    == fixture.engine.card_pack().id_for_name("The Hive"))
        );
        assert!(fixture.engine.player(PlayerId(1)).unwrap().mana.is_empty());
        let forest = fixture.engine.card_pack().id_for_name("Forest");
        let forests = fixture
            .engine
            .objects_in(fixture.engine.location(ZoneKind::Battlefield, None))
            .iter()
            .filter(|object| fixture.engine.card_definition(**object) == forest)
            .collect::<Vec<_>>();
        assert_eq!(forests.len(), 4);
        assert!(forests.iter().all(
            |object| matches!(&fixture.engine.rules_query().object(**object).unwrap().role,
            ObjectRole::Permanent(permanent) if permanent.tapped)
        ));
        assert!(
            fixture
                .engine
                .objects_in(
                    fixture
                        .engine
                        .location(ZoneKind::Graveyard, Some(PlayerId(1)))
                )
                .iter()
                .any(|object| fixture.engine.card_definition(*object)
                    == fixture.engine.card_pack().id_for_name("Sol Ring"))
        );
        results.push((view, opponent, plan.decision));
    }
    assert_eq!(results[0], results[1]);
}
