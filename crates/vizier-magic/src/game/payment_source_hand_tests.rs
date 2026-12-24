//! The next payment sees the hand after the prospective mana-source prefix.
use super::*;
use crate::game::test_support::{FOREST, engine_with_decks};
use crate::state::{
    DiscardCause, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};
use vizier_core::{MatchId, PlayerId};

#[test]
fn prospective_mana_prefix_tracks_departures_and_new_hand_incarnations() {
    let engine = engine_with_decks(MatchId([0xe1; 16]), &[FOREST; 8], &[FOREST; 8]);
    let player = PlayerId(1);
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let library = engine.location(ZoneKind::Library, Some(player));
    let graveyard = engine.location(ZoneKind::Graveyard, Some(player));
    let before = engine.objects_in(hand).to_vec();
    let drawn = *engine.objects_in(library).last().unwrap();
    let departure = ZoneChangeRequest::move_to(
        before[0],
        engine.state.active_game_id(),
        graveyard,
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_reason(ZoneMoveReason::Discard(DiscardCause::Cost));
    let arrival = ZoneChangeRequest::move_to(
        drawn,
        engine.state.active_game_id(),
        hand,
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let sources = ManaSourcePaymentPlan {
        zone_change_batches: vec![vec![departure], vec![arrival]],
        ..Default::default()
    };
    let original = engine.state.canonical_hash();
    let after = engine.post_mana_hand(player, &sources).unwrap();
    assert_eq!(engine.state.canonical_hash(), original);
    assert_eq!(engine.objects_in(hand), before);
    assert_eq!(after.cards.len(), before.len());
    assert!(!after.cards.contains(&before[0]));
    assert!(
        !after.cards.contains(&drawn),
        "arrival has a new incarnation"
    );
    for object in &before[1..] {
        assert!(after.cards.contains(object));
    }
    let query = engine.query_environment().query(&after.state);
    assert!(after.cards.iter().all(|object| {
        query
            .object(*object)
            .is_some_and(|card| card.location == hand)
    }));
    let empty = engine
        .post_mana_hand(player, &ManaSourcePaymentPlan::default())
        .unwrap();
    assert_eq!(empty.cards, before);
    let effect_discard = ZoneChangeRequest::move_to(
        before[1],
        engine.state.active_game_id(),
        graveyard,
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_reason(ZoneMoveReason::Discard(DiscardCause::Effect));
    let unresolved = ManaSourcePaymentPlan {
        zone_change_batches: vec![vec![effect_discard]],
        ..Default::default()
    };
    assert!(matches!(
        engine.post_mana_hand(player, &unresolved),
        Err(EngineFault::InvalidInFlightChoices)
    ));
    assert_eq!(engine.state.canonical_hash(), original);
}
