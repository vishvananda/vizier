//! Nexus Mentality's remove-and-draw mode through an independent recipient root.
use crate::common::{finish_payment, issued, pass, region, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const SOURCE: &str = include_str!("printed-nexus-mentality-sources.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const NEXUS: &str = "6bdbe36f-b46d-4746-baf2-04f0977bb532";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture(counters: u32) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let rows = std::iter::once((NEXUS, A, ZoneKind::Hand, 0))
        .chain(std::iter::once((BEAR, A, ZoneKind::Battlefield, counters)))
        .chain(std::iter::repeat_n(
            (ISLAND, A, ZoneKind::Battlefield, 0),
            4,
        ))
        .chain(std::iter::repeat_n((BEAR, A, ZoneKind::Library, 0), 5))
        .chain(std::iter::repeat_n((BEAR, B, ZoneKind::Library, 0), 5));
    let cards = rows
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
        MatchId([71; 16]),
        [71; 32],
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
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn bear_power(game: &MagicEngine) -> i64 {
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    game.current_characteristics(bear)
        .unwrap()
        .power
        .unwrap()
        .get()
}

#[test]
fn printed_remove_counters_draws_from_independent_recipient_root() {
    for counters in [0, 3] {
        let (game, _) = fixture(counters);
        for viewer in [A, B] {
            let copy = root(&game, viewer).expect("initial recipient root and wire round trip");
            assert_eq!(bear_power(&copy), 2 + i64::from(counters));
        }
        let mut game = root(&game, A).expect("acting independent root");
        let mut id = 1000;
        tap_mana(&mut game, &mut id, A, ISLAND, 4);
        let spell = object_in(&game, Some(A), ZoneKind::Hand, NEXUS);
        let cast = issued(
            &mut game,
            &mut id,
            A,
            &MagicCommand::CastSpell { object: spell },
        );
        assert!(
            game.pending_mode_decision().is_some(),
            "cast outcome {cast:?}"
        );
        let modes = game.pending_mode_decision().expect("modal cast");
        assert_eq!((modes.minimum, modes.maximum), (1, 1));
        assert_eq!(modes.modes.len(), 2);
        let command = modes
            .choose_modes(vec![modes.modes[1]])
            .expect("remove mode");
        let chosen = issued(&mut game, &mut id, A, &command);
        assert!(
            game.pending_target_decision().is_some(),
            "mode outcome {chosen:?}"
        );
        let target = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        let choice = game
            .pending_target_decision()
            .expect("remove mode target")
            .choose_single(Target::Object(target))
            .expect("controlled nonland target");
        let outcome = issued(&mut game, &mut id, A, &choice);
        finish_payment(&mut game, &mut id, outcome);
        for viewer in [A, B] {
            let copy = root(&game, viewer).expect("stack recipient root and wire round trip");
            assert_eq!(bear_power(&copy), 2 + i64::from(counters));
        }
        let mut game = root(&game, A).expect("reconstruct the stack before the removal");
        resolve(&mut game, &mut id);
        assert_eq!(bear_power(&game), 2, "all seeded +1/+1 counters removed");
        assert_eq!(region(&game, A, ZoneKind::Hand).len(), counters as usize);
        assert_eq!(
            region(&game, A, ZoneKind::Library).len(),
            5 - counters as usize
        );
        for viewer in [A, B] {
            let copy = root(&game, viewer).expect("resolved recipient root and wire round trip");
            assert_eq!(bear_power(&copy), 2);
            assert_eq!(region(&copy, A, ZoneKind::Hand).len(), counters as usize);
            assert_eq!(
                region(&copy, A, ZoneKind::Library).len(),
                5 - counters as usize
            );
        }
    }
}
