use crate::game::test_support::move_to_zone;
use crate::state::{MemoVerification, ObjectRole, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const CARDS: &str = r#"
{"oracle_id":"50000000-0000-4000-8000-000000000003","name":"Scope Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
{"oracle_id":"50000000-0000-4000-8000-000000000004","name":"Scope Plot","layout":"normal","mana_cost":"","type_line":"Conspiracy","oracle_text":"Creatures you control have haste."}
{"oracle_id":"50000000-0000-4000-8000-000000000005","name":"Scope Plane","layout":"planar","type_line":"Plane — Ravnica","oracle_text":"All creatures have haste."}
{"oracle_id":"50000000-0000-4000-8000-000000000006","name":"Scope Scheme","layout":"scheme","type_line":"Ongoing Scheme","oracle_text":"Creatures you control have haste."}
"#;

/// A bear, and one card that lies in hand or in the command zone.
fn board(pack: &CardPack, name: &str, face_up: bool) -> MagicEngine {
    let cards = [
        ("Scope Bear", ZoneKind::Battlefield),
        (name, ZoneKind::Hand),
    ]
    .map(|(name, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId([90; 16]), [93; 32], pack.clone(), &setup).unwrap();
    if face_up {
        let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
        let card = engine.objects_in(hand)[0];
        move_to_zone(
            &mut engine,
            card,
            ZoneKind::Command,
            None,
            ObjectRole::ZoneCard,
            1,
        );
    }
    engine
}

/// What each shortcut says of the board. The second reading comes from the
/// stored flags.
fn proofs(engine: &MagicEngine) -> [[bool; 4]; 2] {
    let (game, catalog) = (engine.state.active_game_id(), engine.pack.catalog());
    let rules = &engine.characteristic_rules;
    let state = &engine.state;
    [(); 2].map(|()| {
        [
            state.has_stable_battlefield(game, catalog, rules),
            state.has_observer_free_battlefield(game, catalog, rules),
            state.has_static_free_battlefield(game, catalog, rules),
            state
                .non_pt_observer_candidates(game, catalog, rules)
                .is_some(),
        ]
    })
}

#[test]
fn battlefield_proofs_do_not_hold_beside_a_variant_card() {
    let _verify = MemoVerification::enter();
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    for name in ["Scope Plot", "Scope Plane", "Scope Scheme"] {
        let in_hand = board(&pack, name, false);
        assert_eq!(proofs(&in_hand), [[true; 4]; 2], "{name} in hand");
        let face_up = board(&pack, name, true);
        assert_eq!(proofs(&face_up), [[false; 4]; 2], "{name} face up");
    }
}
