use vizier_core::{MatchId, PlayerId};

use crate::game::test_support::{Driver, engine_with_cardpack_and_opening, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicOutcome};

pub(super) fn entry_scry_uses_existing_resumable_evaluator() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Generic Entry Scry Creature","layout":"normal","type_line":"Creature — Wizard","mana_cost":"{0}","power":"1","toughness":"3","oracle_text":"When this creature enters, scry 2."}"#;
    let pack = crate::game::test_support::oracle_fixture_pack(source);
    let definition = &pack.catalog().abilities[0];
    let (program, _) = pack
        .verified_program(definition.primary_program().unwrap())
        .unwrap();
    assert!(super::supports_invocation(definition, program));
    assert!(
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::PlayerDecision)
    );
    assert!(
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::ReorderRegionTop,
            ))
    );

    let oracle = "00000000-0000-4000-8000-000000000001";
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"entry-scry-test!"),
        pack,
        &[oracle; 6],
        &[oracle; 6],
        1,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = PlayerId(1);
    let subject = object_in(&engine, Some(player), ZoneKind::Hand, oracle);
    let library = engine.location(ZoneKind::Library, Some(player));
    let mut expected = engine.objects_in(library).to_vec();
    let other_library = engine.location(ZoneKind::Library, Some(PlayerId(2)));
    let untouched = engine.objects_in(other_library).to_vec();
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: subject },
    );
    let mut bottom = None;
    for _ in 0..4 {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::Committed(_) => {}
            MagicOutcome::SuspendedObjectGroup(decision) => {
                bottom = Some(decision);
                break;
            }
            other => panic!("entry trigger resolution: {other:?}"),
        }
    }
    let bottom = bottom.expect("entry scry asks for bottom selection");
    assert_eq!(bottom.player, player);
    assert_eq!((bottom.minimum, bottom.maximum), (0, 2));
    driver.checkpoint(&engine);
    let top = driver.submit(
        &mut engine,
        player,
        bottom.choose(Vec::new()).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedObjectGroup(top) = top else {
        panic!("top order: {top:?}");
    };
    assert_eq!((top.minimum, top.maximum), (2, 2));
    driver.checkpoint(&engine);
    let mut reordered = top.candidates.clone();
    reordered.reverse();
    driver.commit(&mut engine, player, top.choose(reordered).unwrap());
    let length = expected.len();
    expected.swap(length - 1, length - 2);
    assert_eq!(engine.objects_in(library), expected);
    assert_eq!(engine.objects_in(other_library), untouched);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    );
}

/// The revealed incarnation is the operand on both sides of the draw.
#[test]
fn revelation_reads_the_revealed_card_across_draw() {
    use crate::game::evaluator::RuntimeQueries as _;
    use crate::game::test_support::node_fixture_pack;
    use crate::state::{MagicEventKind, ObjectReference};

    const SPELL: &str = "00000000-0000-4000-8000-00000000d101";
    const POSITIVE: &str = "00000000-0000-4000-8000-00000000d102";
    const ZERO: &str = "00000000-0000-4000-8000-00000000d103";
    const SHORT: &str = "00000000-0000-4000-8000-00000000d104";
    const NEXT: &str = "00000000-0000-4000-8000-00000000d105";
    let source = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d101","name":"Revelation Probe","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Scry 5, then reveal the top card of your library. If it's a creature card, you draw cards equal to its power and you gain life equal to its toughness."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d102","name":"Revealed One","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"4"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d103","name":"Revealed Zero","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"0","toughness":"5"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d104","name":"Revealed Short Library","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"2","toughness":"7"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d105","name":"Different Next Card","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"9"}"#,
    );
    let pack = node_fixture_pack(source);
    let player = PlayerId(1);
    for (revealed, toughness, short) in [(POSITIVE, 4, false), (ZERO, 5, false), (SHORT, 7, true)] {
        // Setup puts the last deck card in hand. Scry explicitly orders the
        // two library cards, so no choice or shuffle tie-break is assumed.
        let deck = if short {
            vec![revealed, SPELL]
        } else {
            vec![revealed, NEXT, SPELL]
        };
        let mut engine = engine_with_cardpack_and_opening(
            MatchId(*b"revelation-test!"),
            pack.clone(),
            &deck,
            &[SPELL, SPELL],
            1,
        );
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let spell = object_in(&engine, Some(player), ZoneKind::Hand, SPELL);
        let old = object_in(&engine, Some(player), ZoneKind::Library, revealed);
        let live = ObjectReference::Live(old);
        assert_eq!(
            engine.rules_query().object_toughness(&live),
            Some(toughness)
        );
        let next = (!short).then(|| object_in(&engine, Some(player), ZoneKind::Library, NEXT));
        driver.commit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object: spell },
        );
        driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectGroup(bottom) = driver.pass_holder(&mut engine) else {
            panic!("scry must ask for the bottom selection");
        };
        let first_batch = engine.batches().len();
        let mut staged =
            crate::MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap();
        let first = driver.submit(
            &mut engine,
            player,
            bottom.choose(Vec::new()).unwrap(),
            String::new(),
        );
        if let Some(next) = next {
            let MagicOutcome::SuspendedObjectGroup(order) = first else {
                panic!("scry must ask for the top order");
            };
            driver.commit(&mut engine, player, order.choose(vec![old, next]).unwrap());
        } else {
            assert!(matches!(first, MagicOutcome::Committed(_)), "{first:?}");
        }

        let events: Vec<_> = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .collect();
        let mut saw_staged_draw = false;
        // All the events of a resolving command share one transaction.
        // Inspect the intermediate state on either side of the real draw.
        for batch in &engine.batches()[first_batch..] {
            let mut transaction = crate::state::EventTransaction::new(
                &mut staged,
                crate::game::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            );
            for event in &batch.events {
                if let MagicEventKind::CardsDrawn { cards, .. } = &event.kind
                    && let Some(transition) = cards
                        .transitions
                        .iter()
                        .find(|transition| transition.old_object == old)
                {
                    let before = engine.query_environment().query(transaction.state());
                    assert_eq!(before.object_toughness(&live), Some(toughness));
                    transaction.stage(event).unwrap();
                    let after = engine.query_environment().query(transaction.state());
                    let mut retained = live.clone();
                    after.resume_information_reference(&mut retained).unwrap();
                    assert_eq!(
                        retained,
                        ObjectReference::LastKnown(transition.last_known.id)
                    );
                    assert_eq!(after.object_toughness(&retained), Some(toughness));
                    if let Some(next) = next {
                        assert_eq!(
                            after.object_toughness(&ObjectReference::Live(next)),
                            Some(9)
                        );
                    }
                    saw_staged_draw = true;
                } else {
                    transaction.stage(event).unwrap();
                }
            }
            transaction.commit().unwrap();
        }
        assert_eq!(&staged, engine.state());
        let reveal = events
            .iter()
            .position(|event| {
                matches!(&event.kind,
                    MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
                        if *viewer == PlayerId(2) && grants.iter().any(|grant| grant.object == old)
                )
            })
            .expect("the opponent saw the revealed incarnation");
        let draws: Vec<_> = events
            .iter()
            .enumerate()
            .filter_map(|(index, event)| match &event.kind {
                MagicEventKind::CardsDrawn {
                    player: recipient,
                    cards,
                    ..
                } if *recipient == player => Some((index, cards)),
                _ => None,
            })
            .collect();
        let gain_at = events
            .iter()
            .enumerate()
            .find_map(|(index, event)| match &event.kind {
                MagicEventKind::LifeChanged {
                    player: recipient,
                    before,
                    after,
                    ..
                } if *recipient == player && after.get() - before.get() == toughness => Some(index),
                _ => None,
            })
            .expect("life gained from the revealed card");
        assert!(reveal < gain_at);
        if revealed == ZERO {
            assert!(!saw_staged_draw);
            assert!(draws.is_empty());
            assert_eq!(
                engine.rules_query().object_toughness(&live),
                Some(toughness)
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(player)))
                    .last(),
                Some(&old)
            );
        } else {
            assert!(saw_staged_draw);
            let (draw_at, batch) = draws
                .iter()
                .find(|(_, batch)| {
                    batch
                        .transitions
                        .iter()
                        .any(|transition| transition.old_object == old)
                })
                .expect("the actual draw moved the revealed incarnation");
            assert!(reveal < *draw_at && *draw_at < gain_at);
            let transition = batch
                .transitions
                .iter()
                .find(|transition| transition.old_object == old)
                .unwrap();
            let mut retained = live.clone();
            engine
                .rules_query()
                .resume_information_reference(&mut retained)
                .unwrap();
            assert_eq!(
                retained,
                ObjectReference::LastKnown(transition.last_known.id)
            );
            assert_eq!(
                engine.rules_query().object_toughness(&retained),
                Some(toughness)
            );
            if let Some(next) = next {
                assert_eq!(
                    engine
                        .rules_query()
                        .object_toughness(&ObjectReference::Live(next)),
                    Some(9)
                );
            }
        }
        if short {
            assert!(events.iter().any(|event| matches!(event.kind,
                MagicEventKind::FailedDrawAttemptsChanged { player: recipient, before, after, .. }
                    if recipient == player && after > before
            )));
        }
    }
}
