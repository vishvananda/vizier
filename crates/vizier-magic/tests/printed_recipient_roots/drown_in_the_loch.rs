//! Both printed modes use the current candidate's controller.
use crate::common::{issued, pass};
use crate::knight::{object_in, resolve, root};
use crate::target_predicate_helpers::{A, B, BEAR, ISLAND, MOUNTAIN, exercise, pay, puzzle};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Exile, Graveyard, Hand, Stack};
use vizier_magic_wire::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, Target};

const SOURCE: &str = include_str!("drown_in_the_loch.jsonl");
const DROWN: &str = "0f264e5b-264e-4e97-9a8d-8ae1d6a286ce";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const CRYPT: &str = "1573f7f9-672c-421a-b1ac-3d0d8aea59ca";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn with_response() -> (MagicEngine, u64) {
    let mut game = puzzle(
        SOURCE,
        &[
            (ISLAND, A, Battlefield),
            (SWAMP, A, Battlefield),
            (DROWN, A, Hand),
            (CRYPT, A, Battlefield),
            (MOUNTAIN, B, Battlefield),
            (SHOCK, B, Hand),
            (BEAR, B, Battlefield),
            (FOREST, B, Graveyard),
            (SWAMP, B, Graveyard),
        ],
    );
    let mut id = 1;
    let priority = pass(&mut game, &mut id);
    assert!(matches!(&priority, MagicOutcome::Committed(_)));
    let object = object_in(&game, Some(B), Hand, SHOCK);
    let cast = issued(&mut game, &mut id, B, &MagicCommand::CastSpell { object });
    let MagicOutcome::Suspended(choice) = &cast else {
        panic!("Shock target: {cast:?}");
    };
    let command = choice.choose_single(Target::Player(A)).unwrap();
    id = game.pending_command_id().unwrap().0;
    let result = issued(&mut game, &mut id, B, &command);
    pay(&mut game, &mut id, &result);
    let priority = pass(&mut game, &mut id);
    assert!(matches!(&priority, MagicOutcome::Committed(_)));
    (game, id)
}

#[test]
fn counter_mode_only_offers_the_spell() {
    let (mut game, mut id) = with_response();
    exercise(
        &mut game,
        &mut id,
        DROWN,
        Some(0),
        (Stack, SHOCK),
        |after| {
            object_in(after, Some(A), Graveyard, DROWN);
            object_in(after, Some(B), Graveyard, SHOCK);
            object_in(after, None, Battlefield, BEAR);
        },
    );
}

#[test]
fn destroy_mode_only_offers_the_creature_at_equality() {
    let (mut game, mut id) = with_response();
    exercise(
        &mut game,
        &mut id,
        DROWN,
        Some(1),
        (Battlefield, BEAR),
        |after| {
            object_in(after, Some(A), Graveyard, DROWN);
            object_in(after, Some(B), Graveyard, BEAR);
            object_in(after, None, Stack, SHOCK);
        },
    );
}

#[test]
fn response_empties_the_target_controllers_graveyard() {
    let (mut game, mut id) = with_response();
    let object = object_in(&game, Some(A), Hand, DROWN);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    let MagicOutcome::SuspendedModes(prompt) = &cast else {
        panic!("Drown modes: {cast:?}");
    };
    let mode = prompt.choose_one(prompt.modes[1]).unwrap();
    id = game.pending_command_id().unwrap().0;
    let selected = issued(&mut game, &mut id, A, &mode);
    let MagicOutcome::Suspended(targets) = &selected else {
        panic!("Drown targets: {selected:?}");
    };
    let bear = object_in(&game, None, Battlefield, BEAR);
    let command = targets.choose_single(Target::Object(bear)).unwrap();
    id = game.pending_command_id().unwrap().0;
    let result = issued(&mut game, &mut id, A, &command);
    pay(&mut game, &mut id, &result);
    let pack = game.card_pack();
    let activation = AbilityActivation {
        source: object_in(&game, None, Battlefield, CRYPT),
        ability_ordinal: pack.abilities(pack.id_for_oracle(CRYPT).unwrap())[0].ordinal,
    };
    let response = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::ActivateAbility { activation },
    );
    let MagicOutcome::Suspended(choice) = &response else {
        panic!("Crypt target: {response:?}");
    };
    let exile = choice.choose_single(Target::Player(B)).unwrap();
    id = game.pending_command_id().unwrap().0;
    let accepted = issued(&mut game, &mut id, A, &exile);
    pay(&mut game, &mut id, &accepted);
    resolve(&mut game, &mut id);

    for viewer in [A, B] {
        let mut independent = root(&game, viewer).unwrap();
        object_in(&independent, None, Exile, FOREST);
        object_in(&independent, None, Exile, SWAMP);
        object_in(&independent, None, Stack, DROWN);
        let mut next = 901;
        resolve(&mut independent, &mut next);
        object_in(&independent, None, Battlefield, BEAR);
        object_in(&independent, Some(A), Graveyard, DROWN);
        object_in(&independent, None, Stack, SHOCK);
    }
    resolve(&mut game, &mut id);
    assert_eq!(object_in(&game, None, Battlefield, BEAR), bear);
    object_in(&game, Some(A), Graveyard, DROWN);
}
