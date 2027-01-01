use crate::common::{issued, pass};
use crate::entry_target_payment::{
    A, B, BEAR, INGOT, PLAINS, RELIC, WASTES, capture, cast, choose, pay, setup, target_roots,
};
use crate::knight::{cast_target, object_in, resolve, root};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Exile, Graveyard, Hand, Library};
use vizier_magic_wire::{AbilityActivation, MagicCommand, MagicOutcome, Target};

const SOURCE: &str = include_str!("sundering_archaic.jsonl");
const ARCHAIC: &str = "b095526e-94a4-416b-83de-d6271804ccf3";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

#[test]
fn distinct_colors_limit_survives_source_departure_in_both_roots() {
    let (mut game, mut id) = setup(
        SOURCE,
        &[
            (ARCHAIC, A, Hand),
            (PLAINS, A, Battlefield),
            (PLAINS, A, Battlefield),
            (ISLAND, A, Battlefield),
            (ISLAND, A, Battlefield),
            (WASTES, A, Battlefield),
            (WASTES, A, Battlefield),
            (BEAR, B, Battlefield),
            (RELIC, B, Battlefield),
            (INGOT, B, Battlefield),
            (MOUNTAIN, B, Battlefield),
            (BOLT, B, Hand),
        ],
    );
    cast(&mut game, &mut id, ARCHAIC, None);
    let copy = target_roots(&game, Battlefield, BEAR);
    for mut position in [copy, game] {
        let mut id = choose(
            &mut position,
            Battlefield,
            &[BEAR, RELIC],
            &[(None, INGOT), (None, MOUNTAIN)],
        );
        capture(&position, 2, 6);
        assert!(matches!(
            pass(&mut position, &mut id),
            MagicOutcome::Committed(_)
        ));
        let source = object_in(&position, None, Battlefield, ARCHAIC);
        cast_target(&mut position, &mut id, B, BOLT, source);
        resolve(&mut position, &mut id);
        object_in(&position, Some(A), Graveyard, ARCHAIC);
        capture(&position, 2, -1);
        for viewer in [A, B] {
            let mut restored = root(&position, viewer).expect("departed source");
            let mut next = id;
            resolve(&mut restored, &mut next);
            object_in(&restored, None, Exile, BEAR);
            object_in(&restored, None, Battlefield, INGOT);
            object_in(&restored, None, Battlefield, RELIC);
        }
        resolve(&mut position, &mut id);
        object_in(&position, None, Exile, BEAR);
    }
}

#[test]
fn either_graveyard_uses_the_card_owners_library() {
    let (game, id) = setup(
        SOURCE,
        &[
            (ARCHAIC, A, Battlefield),
            (PLAINS, A, Battlefield),
            (WASTES, A, Battlefield),
            (BOLT, B, Graveyard),
            (RELIC, A, Graveyard),
        ],
    );
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let source = object_in(&copy, None, Battlefield, ARCHAIC);
        let mut next = id;
        let MagicOutcome::Suspended(choice) = issued(
            &mut copy,
            &mut next,
            A,
            &MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 1,
                },
            },
        ) else {
            panic!("graveyard target")
        };
        let own = object_in(&copy, Some(A), Graveyard, RELIC);
        assert!(choice.choose_single(Target::Object(own)).is_some());
        let other = object_in(&copy, Some(B), Graveyard, BOLT);
        let answer = choice.choose_single(Target::Object(other)).unwrap();
        next = copy.pending_command_id().unwrap().0;
        let outcome = issued(&mut copy, &mut next, A, &answer);
        pay(&mut copy, &mut next, outcome);
        resolve(&mut copy, &mut next);
        let bottom = object_in(&copy, Some(B), Library, BOLT);
        assert_eq!(
            crate::common::region(&copy, B, Library).first(),
            Some(&bottom)
        );
        object_in(&copy, Some(A), Graveyard, RELIC);
    }
}
