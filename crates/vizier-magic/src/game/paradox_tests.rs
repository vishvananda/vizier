use super::evaluator::RuntimeQueries;
use super::test_support::{CARDS, recipient_truth, setup_battlefield};
use crate::state::{MTG_STATE_HASH_PROFILE, ZoneKind};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn origin_usage_is_atomic_resets_and_survives_independent_recipient_roots() {
    let (mut engine, _, mut driver, _, _) = setup_battlefield(MatchId([231; 16]), CARDS, &[], &[]);
    driver.finish_turn(&mut engine);
    let game = engine.state.active_game_id();
    let before = engine.player(PlayerId(1)).unwrap().turn_usage.clone();
    let outside = |zone, owner| {
        super::cast_origin::outside_hand(
            engine.rules_query(),
            PlayerId(1),
            engine.location(zone, owner),
        )
    };
    assert!(!outside(ZoneKind::Hand, Some(PlayerId(1))));
    assert!(outside(ZoneKind::Hand, Some(PlayerId(2))));
    assert!(!super::cast_origin::outside_hand(
        engine.rules_query(),
        PlayerId(2),
        engine.location(ZoneKind::Hand, Some(PlayerId(2)))
    ));
    let hand = super::cast_origin::after_cast(&before, outside(ZoneKind::Hand, Some(PlayerId(1))))
        .unwrap();
    assert_eq!(hand.spells_cast.get(), 1);
    assert_eq!(hand.nonhand_spells_cast.get(), 0);
    for (origin, owner) in [
        (ZoneKind::Hand, Some(PlayerId(2))),
        (ZoneKind::Graveyard, Some(PlayerId(1))),
        (ZoneKind::Exile, None),
        (ZoneKind::Library, Some(PlayerId(1))),
        (ZoneKind::Command, None),
    ] {
        let after = super::cast_origin::after_cast(&hand, outside(origin, owner)).unwrap();
        assert_eq!(after.spells_cast.get(), 2);
        assert_eq!(after.nonhand_spells_cast.get(), 1);
    }
    let mut overflow = hand.clone();
    overflow.spells_cast = i64::MAX.into();
    assert!(super::cast_origin::after_cast(&overflow, outside(ZoneKind::Exile, None)).is_none());
    assert_eq!(overflow.nonhand_spells_cast.get(), 0);
    let after = super::cast_origin::after_cast(&hand, outside(ZoneKind::Exile, None)).unwrap();
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
        vec![crate::state::MagicEventKind::TurnUsageChanged {
            game,
            player: PlayerId(1),
            before,
            after,
        }],
    );
    assert!(
        matches!(outcome, super::MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
    driver.next_command += 1;
    assert_eq!(
        engine
            .rules_query()
            .player_nonhand_spells_cast_this_turn(PlayerId(1)),
        Some(1)
    );
    assert_eq!(
        engine
            .rules_query()
            .player_nonhand_spells_cast_this_turn(PlayerId(2)),
        Some(0)
    );
    let record = engine.serialization_record();
    let restored =
        crate::MagicEngine::from_serialization_record(engine.card_pack().clone(), record).unwrap();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = restored.semantic_reference_graph(viewer).unwrap();
        let root = crate::MagicEngine::from_semantic_graph(
            MatchId([232; 16]),
            [232; 32],
            restored.card_pack().clone(),
            &graph,
            &recipient_truth(&restored, &graph),
        )
        .unwrap();
        assert_eq!(
            root.rules_query()
                .player_nonhand_spells_cast_this_turn(PlayerId(1)),
            Some(1)
        );
        assert_eq!(
            root.rules_query()
                .player_nonhand_spells_cast_this_turn(PlayerId(2)),
            Some(0)
        );
    }
    let mut old_header = engine.state.clone();
    old_header.header.state_hash_profile = MTG_STATE_HASH_PROFILE - 1;
    assert!(vizier_core::ValidateDomain::validate(&old_header).is_err());
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine
            .rules_query()
            .player_nonhand_spells_cast_this_turn(PlayerId(1)),
        Some(0)
    );
}
