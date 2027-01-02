//! "A creature not named Ebondeath, Dracolich died this turn" reads the name
//! that the record of the death keeps (rules 201.2a and 603.10a). The root of
//! each recipient keeps that name.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const EBONDEATH: &str = "1a6fce11-e77c-41f1-9ff7-9a93b18071db";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("departed_name_sources.jsonl");

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (EBONDEATH, A, ZoneKind::Graveyard),
        (SHOCK, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (BEARS, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 4));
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
        MatchId([92; 16]),
        [92; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn the_name_of_a_dead_creature_survives_both_recipient_roots() {
    let mut game = fixture();
    let mut id = 1;
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let bears = object_in(&game, None, ZoneKind::Battlefield, BEARS);
    cast_target(&mut game, &mut id, A, SHOCK, bears);
    resolve(&mut game, &mut id);
    object_in(&game, Some(B), ZoneKind::Graveyard, BEARS);

    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "departed-name", "after-death");
    }
    let mut copy = root(&game, A).expect("root of the caster");
    let mut command = 1000;
    tap_mana(&mut copy, &mut command, A, SWAMP, 4);
    let ebondeath = object_in(&copy, Some(A), ZoneKind::Graveyard, EBONDEATH);
    let outcome = submit(
        &mut copy,
        &mut command,
        A,
        MagicCommand::CastSpell { object: ebondeath },
    );
    finish_payment(&mut copy, &mut command, outcome);
    pass(&mut copy, &mut command);
    pass(&mut copy, &mut command);
    object_in(&copy, None, ZoneKind::Battlefield, EBONDEATH);
}
