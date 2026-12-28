//! A hidden hand slot names a card, not a temporarily present spell copy.
use super::hidden_slot;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{MagicEventKind, ObjectReference, RegionPlacement, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup, SimulationError};
use vizier_core::{MatchId, ObjectId, PlayerId};

const A: PlayerId = PlayerId(1);
const SOURCE: &str = "00000000-0000-4000-8000-000000009983";
const LIBRARY_SOURCE: &str = "00000000-0000-4000-8000-000000009984";

fn copy_in(setup: &mut SemanticSetup, original: ObjectId, zone: ZoneKind) -> ObjectId {
    let engine = setup.engine();
    let id = engine.state.objects().next_ids(1).unwrap()[0];
    let mut copy =
        crate::game::copy_spell_object::card_copy(engine, &ObjectReference::Live(original), A, id)
            .unwrap();
    copy.location = engine.location(zone, Some(A));
    setup
        .stage(vec![MagicEventKind::ObjectCreated {
            object: Box::new(copy),
            placement: if zone == ZoneKind::Hand {
                RegionPlacement::Position(1)
            } else {
                RegionPlacement::Top
            },
        }])
        .unwrap();
    id
}

#[test]
fn hidden_hand_slots_skip_spell_copies_and_refuse_their_identity() {
    let source = format!(
        "{{\"oracle_id\":\"{SOURCE}\",\"name\":\"Slot Source\",\"layout\":\"normal\",\"mana_cost\":\"{{0}}\",\"type_line\":\"Instant\",\"oracle_text\":\"Draw a card.\"}}\n{{\"oracle_id\":\"{LIBRARY_SOURCE}\",\"name\":\"Library Source\",\"layout\":\"normal\",\"mana_cost\":\"{{0}}\",\"type_line\":\"Instant\",\"oracle_text\":\"Draw a card.\"}}"
    );
    let pack = CardPack::from_json_lines(&source).unwrap();
    let card = pack.id_for_oracle(SOURCE).unwrap();
    let library_card = pack.id_for_oracle(LIBRARY_SOURCE).unwrap();
    let puzzle = PuzzleSetup {
        life: [20, 20],
        cards: [ZoneKind::Hand, ZoneKind::Hand, ZoneKind::Library]
            .into_iter()
            .map(|zone| PuzzleCard {
                definition: if zone == ZoneKind::Library {
                    library_card
                } else {
                    card
                },
                owner: A,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
    };
    let engine = MagicEngine::new_puzzle(MatchId([96; 16]), [97; 32], pack, &puzzle).unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    let hand = setup.engine().location(ZoneKind::Hand, Some(A));
    let original = setup.engine().objects_in(hand)[0];
    let copy = copy_in(&mut setup, original, ZoneKind::Hand);
    let hand_objects = setup.engine().objects_in(hand);
    assert_eq!(hand_objects[1], copy);
    let later_card = hand_objects[2];
    let slot = hidden_slot(setup.engine(), later_card).unwrap();
    assert_eq!((slot.owner, slot.zone, slot.index), (A, ZoneKind::Hand, 1));
    assert_eq!(
        hidden_slot(setup.engine(), copy),
        Err(SimulationError::IncompleteKnowledge)
    );
    assert_eq!(setup.engine().hidden_zone_cards(A).1, vec![card, card]);

    let library_copy = copy_in(&mut setup, original, ZoneKind::Library);
    let slot = hidden_slot(setup.engine(), library_copy).unwrap();
    assert_eq!(
        (slot.owner, slot.zone, slot.index),
        (A, ZoneKind::Library, 0)
    );
    // The diagnostic library hypothesis uses every object position, top first.
    // This preserves its existing mapping; the virtual copy is not a card.
    assert_eq!(
        setup.engine().hidden_zone_cards(A).0,
        vec![card, library_card]
    );
}
