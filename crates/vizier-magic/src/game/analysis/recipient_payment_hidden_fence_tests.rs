//! Known cost returns retain physical components across native zone changes.
use super::*;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{MagicEventKind, ObjectRole, RegionPlacement, ZoneChangeRequest};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use std::sync::OnceLock;
use vizier_core::MatchId;

const VIEWER: PlayerId = PlayerId(1);

fn fixture(twin: bool) -> MagicEngine {
    fixture_with_borrowed(twin, false)
}

fn fixture_with_borrowed(twin: bool, borrowed: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            CardPack::from_json_lines(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-return-costs.jsonl",
            )))
            .unwrap()
        })
        .clone();
    let hidden = if twin { "Island" } else { "Forest" };
    let cards = [
        (
            "Swamp",
            if borrowed { PlayerId(2) } else { VIEWER },
            ZoneKind::Battlefield,
        ),
        ("Island", VIEWER, ZoneKind::Hand),
        ("Forest", VIEWER, ZoneKind::Library),
        (hidden, PlayerId(2), ZoneKind::Hand),
        (hidden, PlayerId(2), ZoneKind::Library),
    ]
    .into_iter()
    .map(|(name, owner, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        MatchId([251; 16]),
        [251; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn moved_to_hand(engine: &MagicEngine, kind: ZoneKind, player: PlayerId) -> MagicEngine {
    let mut setup = SemanticSetup::new(engine.clone()).unwrap();
    let source = setup.engine().objects_in(
        setup
            .engine()
            .location(kind, (kind != ZoneKind::Battlefield).then_some(player)),
    )[0];
    let move_request = ZoneChangeRequest::move_to(
        source,
        setup.engine().state.active_game_id(),
        setup.engine().location(ZoneKind::Hand, Some(player)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = setup.engine().zone_batch(&[move_request]).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    setup.finish().unwrap()
}

#[test]
fn known_payment_returns_survive_native_incarnation_changes() {
    let engine = fixture(false);
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let fence = HiddenFence::new(&engine, VIEWER);
    let after = moved_to_hand(&engine, ZoneKind::Battlefield, VIEWER);
    assert!(after.state.objects().get(source).is_none());
    assert_eq!(
        after
            .objects_in(after.location(ZoneKind::Hand, Some(VIEWER)))
            .len(),
        2
    );
    assert!(fence.unchanged(&after));
    let restored =
        MagicEngine::from_serialization_record(after.pack.clone(), after.serialization_record())
            .unwrap();
    assert!(fence.unchanged(&restored));
}

#[test]
fn payment_returns_keep_hidden_draws_and_foreign_hands_guarded() {
    let engine = fixture(false);
    let fence = HiddenFence::new(&engine, VIEWER);
    assert!(!fence.unchanged(&moved_to_hand(&engine, ZoneKind::Library, VIEWER)));
    assert!(!fence.unchanged(&moved_to_hand(&engine, ZoneKind::Library, PlayerId(2))));
    let mut forged = fence;
    forged.known_cards.clear();
    assert!(!forged.unchanged(&moved_to_hand(&engine, ZoneKind::Battlefield, VIEWER)));
}

#[test]
fn payment_return_facts_do_not_collect_hidden_twin_definitions() {
    let first = fixture(false);
    let second = fixture(true);
    let first_fence = HiddenFence::new(&first, VIEWER);
    let second_fence = HiddenFence::new(&second, VIEWER);
    assert_eq!(first_fence.known_cards, second_fence.known_cards);
    assert_eq!(first_fence.known_cards.len(), 2);
    assert!(first_fence.unchanged(&moved_to_hand(&first, ZoneKind::Battlefield, VIEWER)));
    assert!(second_fence.unchanged(&moved_to_hand(&second, ZoneKind::Battlefield, VIEWER)));
}

#[test]
fn known_foreign_payment_return_preserves_every_hidden_hand_occurrence() {
    let engine = fixture_with_borrowed(false, true);
    let fence = HiddenFence::new(&engine, VIEWER);
    let after = moved_to_hand(&engine, ZoneKind::Battlefield, PlayerId(2));
    assert!(fence.unchanged(&after));
    assert_eq!(
        after
            .objects_in(after.location(ZoneKind::Hand, Some(PlayerId(2))))
            .len(),
        2
    );
    assert!(!fence.unchanged(&moved_to_hand(&engine, ZoneKind::Library, PlayerId(2))));
    let mut forged = fence;
    forged.known_cards.clear();
    assert!(!forged.unchanged(&after));
}
