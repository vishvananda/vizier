//! The creature that Fiery Bombardment's cost takes is read as it last was,
//! so the ability on the stack keeps it across the priority passes (rule
//! 608.2h). The root of each recipient resolves to the same damage.
use crate::common::{issued_payment_with_picks, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BOMBARDMENT: &str = "85842fa9-e7e8-4380-9034-c93a5497d3d8";
const GANG: &str = "30d2437a-87c9-4f88-8fb8-b686d6522677";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn life(game: &MagicEngine) -> i64 {
    game.state().root_instance().players[&B].life.get()
}

#[test]
fn the_sacrificed_creature_is_read_from_independent_roots() {
    let pack = wire_pack(include_str!("fiery_bombardment.jsonl"));
    let mut rows = vec![
        (BOMBARDMENT, A, ZoneKind::Battlefield),
        (GANG, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
    ];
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
    let mut game = MagicEngine::new_puzzle(
        MatchId([94; 16]),
        [94; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != vizier_magic_wire::state::PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, FOREST, 2);
    let source = object_in(&game, None, ZoneKind::Battlefield, BOMBARDMENT);
    let mut outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    while let MagicOutcome::Suspended(choice) = &outcome {
        if game.pending_payment().is_some() {
            break;
        }
        let command = MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups: vec![TargetSelection {
                group_id: choice.groups[0].id,
                targets: vec![Target::Player(B)],
                divisions: Vec::new(),
            }],
        };
        outcome = submit(&mut game, &mut id, A, command);
    }
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("the cost asks for the creature: {outcome:?}");
    };
    let creature = object_in(&game, None, ZoneKind::Battlefield, GANG);
    let next = game.pending_command_id().expect("payment command");
    let outcome = issued_payment_with_picks(&mut game, &payment, next, &[creature]);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    // The cost took the creature before the ability resolves.
    object_in(&game, Some(A), ZoneKind::Graveyard, GANG);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "fiery-bombardment", "on-stack");
        let mut copy = root(&game, viewer).expect("recipient root");
        let mut next = 1000;
        for _ in 0..2 {
            pass(&mut copy, &mut next);
        }
        assert_eq!(life(&copy), 17);
    }
}
