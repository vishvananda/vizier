//! Printed counter-qualified target is rechecked after recipient reconstruction.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SQUIRTER: &str = "a65ba9bd-1bc6-41c1-a2a4-04b97a5e9541";
const TARGET: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const NEAR_MISS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const HEXMAGE: &str = "fcb2a95b-cef0-4b29-8b2b-538f380aff2b";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SOURCES: &str = include_str!("helium-sources.jsonl");

fn has_flying(game: &MagicEngine) -> bool {
    let object = object_in(game, None, ZoneKind::Battlefield, TARGET);
    let flying = game
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    game.current_characteristics(object)
        .unwrap()
        .keywords
        .contains(&flying)
}

fn printed_activation(game: &MagicEngine, oracle: &str) -> u32 {
    let pack = game.card_pack();
    let id = pack.id_for_oracle(oracle).expect("printed identity");
    let abilities = pack.abilities(id);
    let mut activated = abilities.iter().filter(|entry| entry.activation.is_some());
    let ordinal = activated.next().expect("printed activated ability").ordinal;
    assert!(activated.next().is_none(), "one activation on {oracle}");
    ordinal
}

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (SQUIRTER, A, ZoneKind::Hand, 0),
        (TARGET, B, ZoneKind::Battlefield, 1),
        (NEAR_MISS, B, ZoneKind::Battlefield, 0),
        (HEXMAGE, B, ZoneKind::Battlefield, 0),
        (ISLAND, A, ZoneKind::Library, 0),
        (SWAMP, B, ZoneKind::Library, 0),
    ];
    rows.extend(std::iter::repeat_n(
        (ISLAND, A, ZoneKind::Battlefield, 0),
        6,
    ));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([114; 16]),
        [114; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    // Cast Squirter after setup instead of entering it simultaneously with
    // all the other creatures. Its printed Graft supplies its own counters.
    tap_mana(&mut game, &mut id, A, ISLAND, 5);
    let in_hand = object_in(&game, Some(A), ZoneKind::Hand, SQUIRTER);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: in_hand },
    );
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    let entrant = object_in(&game, None, ZoneKind::Battlefield, SQUIRTER);
    {
        let flow = game.state().active_flow_context().expect("active flow");
        let state = flow.objects().find(|(id, _)| *id == entrant).unwrap().1;
        assert_eq!(
            state
                .counters
                .values()
                .map(|count| count.get())
                .sum::<i64>(),
            3
        );
    }
    (game, id)
}

#[test]
fn printed_squirter_target_counter_is_rechecked_in_independent_roots() {
    let (mut game, mut id) = fixture();
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    let source = object_in(&game, None, ZoneKind::Battlefield, SQUIRTER);
    let target = object_in(&game, None, ZoneKind::Battlefield, TARGET);
    let other = object_in(&game, None, ZoneKind::Battlefield, NEAR_MISS);
    let ordinal = printed_activation(&game, SQUIRTER);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("target choice: {outcome:?}")
    };
    assert!(
        choice.choose_single(Target::Object(other)).is_none(),
        "counterless creature must not be offered"
    );
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        choice.choose_single(Target::Object(target)).unwrap(),
    );
    finish_payment(&mut game, &mut id, outcome);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "helium", "before-resolution");
        let mut copy = root(&game, viewer).expect("root at ability on stack");
        let mut branch_id = 5000 + u64::from(viewer.0) * 100;
        if viewer == A {
            resolve(&mut copy, &mut branch_id);
            assert!(has_flying(&copy), "positive recipient continuation");
        } else {
            assert!(matches!(
                pass(&mut copy, &mut branch_id),
                MagicOutcome::Committed(_)
            ));
            let target = object_in(&copy, None, ZoneKind::Battlefield, TARGET);
            let hexmage = object_in(&copy, None, ZoneKind::Battlefield, HEXMAGE);
            let ordinal = printed_activation(&copy, HEXMAGE);
            let outcome = submit(
                &mut copy,
                &mut branch_id,
                B,
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source: hexmage,
                        ability_ordinal: ordinal,
                    },
                },
            );
            let MagicOutcome::Suspended(choice) = outcome else {
                panic!("Hexmage target choice: {outcome:?}");
            };
            let outcome = submit(
                &mut copy,
                &mut branch_id,
                B,
                choice.choose_single(Target::Object(target)).unwrap(),
            );
            finish_payment(&mut copy, &mut branch_id, outcome);
            object_in(&copy, Some(B), ZoneKind::Graveyard, HEXMAGE);
            resolve(&mut copy, &mut branch_id);
            let flow = copy.state().active_flow_context().unwrap();
            let state = flow.objects().find(|(id, _)| *id == target).unwrap().1;
            assert!(
                state.counters.is_empty(),
                "Hexmage removed the qualifying counter"
            );
            resolve(&mut copy, &mut branch_id);
            assert!(
                !has_flying(&copy),
                "loss of last counter invalidates the target at resolution"
            );
        }
    }
    assert!(
        !has_flying(&game),
        "recipient branches do not mutate the original"
    );
}
