use super::*;
use crate::game::test_support::{CARDS, Driver};
use crate::state::{RuleTag, ZoneChangeRequest};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

#[test]
fn search_counts_only_the_ordered_hand_cards_that_reach_the_library() {
    let pack = CardPack::from_json_lines(CARDS).expect("basic card pack");
    let player = PlayerId(2);
    let cards = ["Forest", "Island", "Mountain"]
        .into_iter()
        .map(|name| PuzzleCard {
            definition: pack.id_for_name(name).expect("basic land"),
            owner: player,
            zone: ZoneKind::Hand,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [92; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("hand exchange puzzle");
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let library = engine.location(ZoneKind::Library, Some(player));
    let command = engine.location(ZoneKind::Command, None);
    let [arrived, redirected, unrelated] = engine.objects_in(hand) else {
        panic!("three cards in hand")
    };
    let requests = [
        (*arrived, library),
        (*redirected, command),
        (*unrelated, library),
    ]
    .into_iter()
    .map(|(object, destination)| {
        ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            destination,
            crate::state::RegionPlacement::Top,
            crate::state::ObjectRole::ZoneCard,
        )
    })
    .collect();
    // A hypothetical replacement's command-zone destination is already
    // present in the ordinary reducer events used by the receipt counter.
    let (_, events) = engine
        .preview_boundary_prefix_events(
            Driver::new().meta(&engine, PlayerId(1)),
            RulesSource::Rule(RuleTag(104)),
            BoundaryPlan {
                before_zone_change_batches: vec![requests],
                ..BoundaryPlan::default()
            },
        )
        .expect("ordinary zone events with a diverted arrival");
    assert_eq!(
        count_library_arrivals(&events, &[*arrived, *redirected], hand, library),
        1
    );
    assert_eq!(
        count_library_arrivals(&events, &[*redirected], hand, library),
        0
    );
}
