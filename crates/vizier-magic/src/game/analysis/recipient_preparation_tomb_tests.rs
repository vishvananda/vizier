//! A resolved ability's scalar choice keeps its exact source identity.
use super::*;

fn tomb_fixture(hidden: &str) -> Fixture {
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
        card("Alchor's Tomb", PlayerId(1), ZoneKind::Battlefield),
        card("Forest", PlayerId(1), ZoneKind::Battlefield),
        card("Fog", PlayerId(1), ZoneKind::Hand),
        card("Black Lotus", PlayerId(1), ZoneKind::Battlefield),
    ];
    cards.extend((0..40).map(|_| card(hidden, PlayerId(2), ZoneKind::Library)));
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
    let find = |name: &str| {
        fixture
            .engine
            .objects_in(fixture.engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| {
                fixture.engine.card_definition(*object)
                    == fixture.engine.card_pack().id_for_name(name)
            })
            .unwrap()
    };
    let tomb = find("Alchor's Tomb");
    let forest = find("Forest");
    let mut driver = Driver::new();
    driver.next_command = 100;
    let outcome = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: tomb,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(target) = outcome else {
        panic!("Tomb target: {outcome:?}")
    };
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        target.choose_single(crate::Target::Object(forest)).unwrap(),
    );
    for _ in 0..2 {
        driver.pass_holder(&mut fixture.engine);
        if fixture.engine.pending_value_decision().is_some() {
            break;
        }
    }
    let choice = fixture.engine.pending_value_decision().expect("Tomb color");
    let value = crate::state::DecisionValue::Color(crate::state::Color::Blue);
    assert!(choice.candidates.contains(&value));
    let origin = fixture.engine.in_flight.as_ref().unwrap().meta.command_id.0;
    let outcome = submit(
        &mut fixture.engine,
        PlayerId(1),
        origin,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value,
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "Tomb color: {outcome:?}"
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
    let lotus = fixture
        .engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|activation| activation.mana_kind == Some(ManaKind::Green.into()))
        .unwrap();
    driver.next_command = 200;
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation: lotus },
    );
    fixture
}

#[test]
fn private_payment_keeps_external_scalar_choice_from_alchors_tomb() {
    let mut twins = Vec::new();
    for hidden in ["Forest", "Mountain"] {
        let mut fixture = tomb_fixture(hidden);
        let view = fixture.view();
        let graph = view.recipient().graph();
        let reference = |name| {
            let definition = fixture.engine.card_pack().id_for_name(name).unwrap();
            let row = graph
                .battlefield
                .iter()
                .find(|row| row.representation.card_definition() == Some(definition))
                .unwrap();
            crate::SemanticObjectReference::Present(row.handle)
        };
        let tomb = reference("Alchor's Tomb");
        let forest = reference("Forest");
        let activation = graph
            .ability_snapshots
            .iter()
            .find(|ability| {
                ability.references.source == Some(tomb) && ability.references.activated.is_some()
            })
            .expect("retained Tomb activation");
        assert!(graph.effects.iter().any(|effect| {
            effect.source == SemanticCostSource::Ability(activation.handle)
                && matches!(&effect.kind, crate::state::EffectKind::Continuous(continuous)
                    if continuous.parts.iter().any(|part| part.layer == crate::state::ContinuousLayer::Color))
                && effect.captured
                    == [
                        crate::state::TypedValue::Object(forest),
                        crate::state::TypedValue::Color(crate::state::Color::Blue),
                    ]
        }));
        let limits = PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        };
        let prepared = prepare_recipient_interactions(
            fixture.engine.card_pack(),
            &view
                .recipient()
                .search_request(&CostFactsOnly, &[], 1, [97; 32]),
            view.view(),
            limits,
        )
        .expect("Tomb choice beside ordinary Fog payment");
        let plan = prepared
            .payments
            .into_iter()
            .find_map(|offer| offer.report.ok()?.plan)
            .expect("retained Lotus pays Fog");
        let payment = fixture.cast("Fog");
        let pending = fixture.view();
        let request = pending
            .recipient()
            .search_request(&CostFactsOnly, &[], 1, [97; 32]);
        let picks = vec![pending.view().payment.as_ref().unwrap().floating[0].id];
        let prefix = prepare_recipient_payment_prefix(
            fixture.engine.card_pack(),
            &request,
            pending.view(),
            &picks,
            limits,
        )
        .expect("floating prefix");
        assert!(prefix.selected.remaining.is_empty());
        let whole = plan_recipient_payment_with_picks(
            fixture.engine.card_pack(),
            &request,
            pending.view(),
            &picks,
            limits,
        )
        .unwrap()
        .plan
        .unwrap();
        assert_eq!(whole.life_after, plan.life_after);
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
            "Fog: {outcome:?}"
        );
        assert_eq!(
            fixture.engine.player(PlayerId(1)).unwrap().life.get(),
            whole.life_after
        );
        twins.push((view, plan.decision));
    }
    assert_eq!(twins[0], twins[1]);
}
