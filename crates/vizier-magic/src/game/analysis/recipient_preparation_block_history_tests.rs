//! A normal block declaration must not disable payment from retained mana.
use super::*;

#[test]
fn private_payment_after_blocks_keeps_turn_scoped_scalar_history() {
    assert_eq!(
        block_history_payment("Forest", false),
        block_history_payment("Mountain", false)
    );
}

fn blocked_fixture(opponent: &str, deathtouch: bool) -> Fixture {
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
        card("Fog", PlayerId(1), ZoneKind::Hand),
        card(
            if deathtouch {
                "Rukh Egg"
            } else {
                "Grizzly Bears"
            },
            PlayerId(1),
            ZoneKind::Battlefield,
        ),
        card(
            if deathtouch {
                "Gifted Aetherborn"
            } else {
                "Grizzly Bears"
            },
            PlayerId(2),
            ZoneKind::Battlefield,
        ),
        card("Black Lotus", PlayerId(1), ZoneKind::Battlefield),
    ];
    if deathtouch {
        cards.push(card("Adamant Will", PlayerId(1), ZoneKind::Hand));
    }
    cards.extend((0..40).map(|_| card(opponent, PlayerId(2), ZoneKind::Library)));
    let mut fixture = Fixture::with_cards(pack, cards);
    let bears = [PlayerId(1), PlayerId(2)].map(|player| {
        fixture
            .engine
            .objects_in(fixture.engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| {
                fixture.engine.card_definition(*object)
                    == fixture
                        .engine
                        .pack
                        .id_for_name(if deathtouch && player == PlayerId(2) {
                            "Gifted Aetherborn"
                        } else if deathtouch {
                            "Rukh Egg"
                        } else {
                            "Grizzly Bears"
                        })
                    && fixture.engine.owner(*object) == Some(player)
            })
            .unwrap()
    });
    let mut driver = Driver::new();
    driver.next_command = 100;
    if deathtouch {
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
        let will = fixture
            .engine
            .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .copied()
            .find(|object| {
                fixture.engine.card_definition(*object)
                    == fixture.engine.card_pack().id_for_name("Adamant Will")
            })
            .unwrap();
        driver.cast_target(
            &mut fixture.engine,
            PlayerId(1),
            will,
            crate::Target::Object(bears[0]),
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
    }
    driver.enter_attack_declaration(&mut fixture.engine);
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![bears[0]],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut fixture.engine);
    driver.commit(
        &mut fixture.engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker: bears[1],
                attacker: bears[0],
            }],
        },
    );
    if deathtouch {
        for _ in 0..2 {
            let outcome = driver.pass_holder(&mut fixture.engine);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "native deathtouch combat: {outcome:?}; {:?}",
                crate::game::analysis::fault_capture::notes().subject
            );
        }
        // The check after the damage forgot the deathtouch record of the
        // survivor and left its marked damage (rules 702.2b and 704.5h).
        assert!(
            matches!(&fixture.engine.rules_query().object(bears[0]).unwrap().role,
            ObjectRole::Permanent(permanent) if permanent.damage.deathtouch_sources.is_empty()
                && permanent.damage.marked > crate::state::GameInt::ZERO)
        );
        assert!(fixture.engine.rules_query().object(bears[1]).is_some());
    }
    let lotus = fixture
        .engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|ability| ability.mana_kind == Some(ManaKind::Green.into()))
        .unwrap();
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation: lotus },
    );
    fixture
}

fn block_history_payment(
    opponent: &str,
    deathtouch: bool,
) -> (crate::PlayerView, crate::SimulationDecision) {
    let mut fixture = blocked_fixture(opponent, deathtouch);
    let view = fixture.view();
    let graph = view.recipient().graph();
    assert!(
        !graph.snapshots.is_empty(),
        "departed Lotus supplies the mana"
    );
    assert_eq!(
        graph
            .battlefield
            .iter()
            .filter(|row| row.designations.iter().any(|designation| {
                designation.kind == crate::state::BLOCKED_THIS_TURN_DESIGNATION
                    && matches!(designation.value, crate::state::TypedValue::Bool(true))
                    && matches!(
                        designation.duration,
                        crate::state::Duration::UntilEndOfTurn(_)
                    )
            }))
            .count(),
        2,
        "the actual declaration records each surviving participant"
    );
    let before = fixture.engine.serialization_record();
    let request = view
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [97; 32]);
    let limits = PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..Default::default()
    };
    let prepared =
        prepare_recipient_interactions(fixture.engine.card_pack(), &request, view.view(), limits)
            .expect("private Fog payment after a normal block declaration");
    let plan = prepared
        .payments
        .into_iter()
        .find_map(|offer| offer.report.ok()?.plan)
        .expect("payable Fog");
    assert_eq!(fixture.engine.serialization_record(), before);
    let payment = fixture.cast("Fog");
    let pending_view = fixture.view();
    let request = pending_view
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [97; 32]);
    let picks = pending_view
        .view()
        .payment
        .as_ref()
        .unwrap()
        .floating
        .iter()
        .take(1)
        .map(|offer| offer.id)
        .collect::<Vec<_>>();
    let prefix = prepare_recipient_payment_prefix(
        fixture.engine.card_pack(),
        &request,
        pending_view.view(),
        &picks,
        limits,
    )
    .expect("selected floating prefix");
    assert!(prefix.selected.remaining.is_empty());
    let whole = plan_recipient_payment_with_picks(
        fixture.engine.card_pack(),
        &request,
        pending_view.view(),
        &picks,
        limits,
    )
    .expect("whole Pay")
    .plan
    .expect("payable");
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
        "host payment: {outcome:?}"
    );
    assert_eq!(
        fixture.engine.player(PlayerId(1)).unwrap().life.get(),
        whole.life_after
    );
    (view, plan.decision)
}

#[test]
fn private_payment_is_independent_after_deathtouch_on_an_indestructible_survivor() {
    assert_eq!(
        block_history_payment("Forest", true),
        block_history_payment("Mountain", true)
    );
}
