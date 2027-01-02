//! One resolving trigger creates a single play from two exile receipts.
use crate::common::{advance_quietly, issued, issued_payment, submit, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{Duration, GameInt, PhaseKind, StepKind, TypedValue, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SKULL: &str = "f3d935cd-d582-464a-a13b-bb84a53da4a1";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn enter_main(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..100 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        assert!(matches!(
            advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("main phase not reached");
}

fn death_trigger() -> MagicEngine {
    let pack = wire_pack(include_str!("flameskull.jsonl"));
    let mut cards = Vec::new();
    for (oracle, owner, zone, count) in [
        (SKULL, A, ZoneKind::Battlefield, 1),
        (SHOCK, A, ZoneKind::Hand, 1),
        (MOUNTAIN, A, ZoneKind::Battlefield, 4),
        (FOREST, A, ZoneKind::Library, 5),
        (MOUNTAIN, B, ZoneKind::Library, 5),
    ] {
        cards.extend(
            std::iter::repeat_with(|| PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .take(count),
        );
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([222; 16]),
        [222; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    enter_main(&mut game, &mut id, A);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let object = object_in(&game, None, ZoneKind::Battlefield, SKULL);
    cast_target(&mut game, &mut id, A, SHOCK, object);
    resolve(&mut game, &mut id);
    object_in(&game, Some(A), ZoneKind::Graveyard, SKULL);
    game
}

fn grant_root(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    root_with_graph(game, viewer, |graph| {
        let [first, second] = graph.effects.as_slice() else {
            panic!("expected exactly two exile grants")
        };
        assert_eq!(first.source, second.source);
        assert_eq!(first.created_at, second.created_at);
        assert_eq!(first.program, second.program);
        assert_eq!(first.duration, second.duration);
        assert_ne!(first.captured[0], second.captured[0]);
        for row in [first, second] {
            assert_eq!(row.controller, Some(A));
            assert!(matches!(
                row.duration,
                Duration::UntilNextStep {
                    player: A,
                    step: StepKind::Cleanup,
                    ..
                }
            ));
            assert!(matches!(row.captured.as_slice(), [
                TypedValue::Object(_), TypedValue::Integer(code),
                TypedValue::Integer(_), TypedValue::Integer(left)
            ] if code.get() == -3 && left.get() == 1));
        }
    })
    .unwrap()
}

fn spend(game: &mut MagicEngine, land: bool) {
    let mut id = 2000;
    let body = object_in(game, None, ZoneKind::Exile, SKULL);
    let top = object_in(game, None, ZoneKind::Exile, FOREST);
    let play = MagicCommand::PlayLand { object: top };
    let cast = MagicCommand::CastSpell { object: body };
    tap_mana(game, &mut id, A, MOUNTAIN, 3);
    if land {
        assert!(matches!(
            issued(game, &mut id, A, &play),
            MagicOutcome::Committed(_)
        ));
        object_in(game, None, ZoneKind::Battlefield, FOREST);
        assert!(matches!(
            submit(game, &mut id, A, cast),
            MagicOutcome::Rejected(_)
        ));
        object_in(game, None, ZoneKind::Exile, SKULL);
    } else {
        match issued(game, &mut id, A, &cast) {
            MagicOutcome::Committed(_) => {}
            MagicOutcome::SuspendedPayment(payment) => {
                assert!(matches!(
                    issued_payment(game, &payment, ClientCommandId(id)),
                    MagicOutcome::Committed(_)
                ));
                id += 1;
            }
            other => panic!("unexpected grant cast {other:?}"),
        }
        object_in(game, None, ZoneKind::Stack, SKULL);
        resolve(game, &mut id);
        object_in(game, None, ZoneKind::Battlefield, SKULL);
        assert!(matches!(
            submit(game, &mut id, A, play),
            MagicOutcome::Rejected(_)
        ));
        object_in(game, None, ZoneKind::Exile, FOREST);
    }
    for viewer in [A, B] {
        root_with_graph(game, viewer, |graph| assert!(graph.effects.is_empty())).unwrap();
    }
}

#[test]
fn both_recipients_resume_the_death_trigger_and_can_spend_exactly_once() {
    let game = death_trigger();
    for viewer in [A, B] {
        let mut local = root(&game, viewer).unwrap();
        let mut id = 1000;
        resolve(&mut local, &mut id);
        for recipient in [A, B] {
            spend(&mut grant_root(&local, recipient), true);
            spend(&mut grant_root(&local, recipient), false);
        }
        enter_main(&mut local, &mut id, B);
        let object = object_in(&local, None, ZoneKind::Exile, FOREST);
        assert!(matches!(
            submit(&mut local, &mut id, B, MagicCommand::PlayLand { object }),
            MagicOutcome::Rejected(_)
        ));
        // The refused command keeps its identity.
        id += 1;
        enter_main(&mut local, &mut id, A);
        spend(&mut grant_root(&local, viewer), true);
    }
}

#[test]
fn expanded_count_and_displaced_controller_are_refused() {
    let mut game = death_trigger();
    resolve(&mut game, &mut 1000);
    for viewer in [A, B] {
        grant_root(&game, viewer);
        assert!(matches!(
            root_with_graph(&game, viewer, |graph| {
                graph.effects[0].captured[3] = TypedValue::Integer(GameInt::new(2));
            }),
            Err(SimulationError::InvalidObservation)
        ));
        assert!(matches!(
            root_with_graph(&game, viewer, |graph| {
                graph.effects[1].created_at = graph.history.turn_started_at;
            }),
            Err(SimulationError::InvalidObservation)
        ));
        assert!(matches!(
            root_with_graph(&game, viewer, |graph| {
                graph.effects[1].controller = Some(B);
            }),
            Err(SimulationError::InvalidObservation)
        ));
    }
}
