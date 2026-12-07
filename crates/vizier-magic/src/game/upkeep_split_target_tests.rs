//! Infernal Denizen's opponent chooses during resolution after the unpaid tap.
use super::*;

const DENIZEN: &str = "2f33aced-c737-4b3c-ba25-aff7b340c2d7";

#[test]
fn unpaid_upkeep_offers_control_to_the_opponent() {
    for take in [true, false] {
        let (mut engine, _, mut driver, _, second) = setup_battlefield_with_pack(
            MatchId(*b"upkeep-control-1"),
            supported_playtest_pack(),
            &[],
            &[DENIZEN, BEARS],
        );
        let [source, victim] = second.try_into().unwrap();
        let outcome = pending_source_upkeep_resolution(&mut engine, &mut driver, "unpaid upkeep");
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert!(source_is_tapped(&engine, source));
        let choice = engine
            .pending_object_choice_decision()
            .expect("opponent's resolution choice");
        assert_eq!(choice.player, PlayerId(1));
        assert_eq!(choice.authority, PlayerId(1));
        assert!(choice.candidates.contains(&victim));
        assert!(engine.pending_target_decision().is_none());
        driver.checkpoint(&engine);
        let answer = if take {
            choice.choose(victim).unwrap()
        } else {
            choice.cancel()
        };
        driver.commit(&mut engine, PlayerId(1), answer);
        let controller = if take { PlayerId(1) } else { PlayerId(2) };
        assert_eq!(engine.controller(victim), Some(controller));
        assert_eq!(engine.controller(source), Some(PlayerId(2)));
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("replay"),
            engine.state
        );
        crate::game::tests::instance_isolation::move_card(&mut engine, source, ZoneKind::Graveyard);
        assert_eq!(engine.controller(victim), Some(PlayerId(2)));
    }
}

#[test]
fn paid_upkeep_sacrifices_swamps_without_offering_control() {
    let (mut engine, _, mut driver, _, second) = setup_battlefield_with_pack(
        MatchId(*b"upkeep-control-2"),
        supported_playtest_pack(),
        &[],
        &[DENIZEN, SWAMP, SWAMP],
    );
    let [source, first, second] = second.try_into().unwrap();
    let outcome = pending_source_upkeep_resolution(&mut engine, &mut driver, "pay upkeep");
    let MagicOutcome::SuspendedObjectGroup(payment) = outcome else {
        panic!("two-Swamp upkeep cost: {outcome:?}");
    };
    assert_eq!(payment.player, PlayerId(2));
    assert_eq!((payment.minimum, payment.maximum), (2, 2));
    assert!(payment.choose(vec![first]).is_none());
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        payment.choose(vec![first, second]).unwrap(),
    );
    assert!(engine.pending_target_decision().is_none());
    assert!(engine.state.objects().get(first).is_none());
    assert!(engine.state.objects().get(second).is_none());
    assert!(!source_is_tapped(&engine, source));
    assert_eq!(engine.controller(source), Some(PlayerId(2)));
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}

fn source_is_tapped(engine: &MagicEngine, source: ObjectId) -> bool {
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(source).expect("source").role
    else {
        panic!("source permanent");
    };
    permanent.tapped
}
