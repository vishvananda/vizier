//! The protection of a player from a chosen color (rules 608.2d and 702.16b).
//! The choice waits while the ability resolves, and the color that the effect
//! keeps is public: the root of each recipient keeps both.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{Color, DecisionValue, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TIGER: &str = "7d71a78d-fda8-424d-b343-b901a0df3acf";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("player_color_protection_sources.jsonl");

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (TIGER, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 4));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 3));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 3));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn the_chosen_color_of_a_protected_player_survives_both_recipient_roots() {
    let mut game = fixture();
    let mut id = 1;
    tap_mana(&mut game, &mut id, A, PLAINS, 4);
    let tiger = object_in(&game, Some(A), ZoneKind::Hand, TIGER);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: tiger },
    );
    finish_payment(&mut game, &mut id, outcome);
    for _ in 0..4 {
        if game.pending_value_decision().is_some() {
            break;
        }
        pass(&mut game, &mut id);
    }
    let choice = game.pending_value_decision().expect("color choice");
    assert_eq!(choice.player, A);
    assert_eq!(choice.candidates.len(), 5);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "player-color-protection", "asked");
    }
    id = game.pending_command_id().expect("color command").0;
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Color(Color::Red),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "player-color-protection", "protected");
    }
    // A red spell of the protected player's root cannot target that player.
    let mut copy = root(&game, A).expect("root of the protected player");
    let mut command = 1000;
    tap_mana(&mut copy, &mut command, A, MOUNTAIN, 1);
    let shock = object_in(&copy, Some(A), ZoneKind::Hand, SHOCK);
    let outcome = submit(
        &mut copy,
        &mut command,
        A,
        MagicCommand::CastSpell { object: shock },
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("target choice: {outcome:?}");
    };
    assert!(targets.choose_single(Target::Player(B)).is_some());
    assert!(
        targets.choose_single(Target::Player(A)).is_none(),
        "protected player"
    );
}
