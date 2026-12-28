//! Sword of the Meek's graveyard trigger and optional attachment across recipient roots.
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SWORD: &str = "215c287d-56a5-46da-b49e-8524b6d320a4";
const ELF: &str = "3f3b2c10-21f8-4e13-be83-4ef3fa36e123";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("sword_of_the_meek_sources.jsonl");

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (SWORD, A, ZoneKind::Graveyard),
        (ELF, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
    }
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
        MatchId([166; 16]),
        [166; 32],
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
    game
}

fn elf_stats(game: &MagicEngine) -> (i64, i64) {
    let elf = object_in(game, None, ZoneKind::Battlefield, ELF);
    let chars = game.current_characteristics(elf).unwrap();
    (chars.power.unwrap().get(), chars.toughness.unwrap().get())
}

fn cast_elf(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, FOREST, 1);
    let elf = object_in(game, Some(A), ZoneKind::Hand, ELF);
    let command = MagicCommand::CastSpell { object: elf };
    game.player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("controller can bind the printed creature cast");
    let outcome = issued(game, id, A, &command);
    finish_payment(game, id, outcome);
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    assert_eq!(elf_stats(game), (1, 1));
    object_in(game, Some(A), ZoneKind::Graveyard, SWORD);
}

fn reach_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..6 {
        if game.pending_object_choice_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "advance to Sword's optional return: {outcome:?}"
        );
    }
    panic!("Sword's optional return was not offered");
}

fn choose(game: &mut MagicEngine, answer: bool) {
    let decision = game
        .pending_object_choice_decision()
        .expect("Sword return choice");
    assert_eq!(decision.authority, A);
    object_in(game, Some(A), ZoneKind::Graveyard, SWORD);
    assert!(game.offers_optional_resolution(decision.source));
    assert_eq!(decision.candidates, vec![decision.source]);
    let command = if answer {
        decision
            .choose(decision.source)
            .expect("offered optional return")
    } else {
        decision.cancel()
    };
    game.player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("controller can bind the optional return");
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

#[test]
fn printed_sword_of_the_meek_return_and_decline_survive_recipient_roots() {
    let initial = fixture();
    for initial_viewer in [A, B] {
        view_roundtrip_and_root(&initial, initial_viewer, "sword", "initial");
        let mut game = root(&initial, initial_viewer).expect("initial independent root");
        let mut id = 1000 + u64::from(initial_viewer.0) * 100;
        cast_elf(&mut game, &mut id);
        for trigger_viewer in [A, B] {
            view_roundtrip_and_root(&game, trigger_viewer, "sword", "trigger on stack");
            let mut trigger = root(&game, trigger_viewer).expect("trigger root");
            let mut trigger_id = 3000 + u64::from(trigger_viewer.0) * 100;
            reach_choice(&mut trigger, &mut trigger_id);
            for viewer in [A, B] {
                view_roundtrip_and_root(&trigger, viewer, "sword", "optional return");
            }
            match root(&trigger, B) {
                Err(SimulationError::IncompleteKnowledge) => {}
                Ok(mut observer) => {
                    let decision = observer
                        .pending_object_choice_decision()
                        .expect("observer root retains the pending choice");
                    assert_eq!(decision.authority, A);
                    assert!(observer.offers_optional_resolution(decision.source));
                    assert_eq!(decision.candidates, vec![decision.source]);
                    let command = decision
                        .choose(decision.source)
                        .expect("offered optional return");
                    assert!(
                        observer
                            .player_view_action_for_command(
                                &mut ViewerProjection::for_player_view(B, 7),
                                B,
                                &command,
                            )
                            .is_err()
                    );
                    let mut command_id = observer.pending_command_id().unwrap().0;
                    assert!(matches!(
                        submit(&mut observer, &mut command_id, B, command),
                        MagicOutcome::Rejected(_)
                    ));
                }
                Err(error) => panic!("observer root: {error:?}"),
            }
            for answer in [true, false] {
                let mut choice = root(&trigger, A).expect("chooser root");
                choose(&mut choice, answer);
                if answer {
                    object_in(&choice, None, ZoneKind::Battlefield, SWORD);
                    assert_eq!(elf_stats(&choice), (2, 3));
                } else {
                    object_in(&choice, Some(A), ZoneKind::Graveyard, SWORD);
                    assert_eq!(elf_stats(&choice), (1, 1));
                }
                for viewer in [A, B] {
                    view_roundtrip_and_root(&choice, viewer, "sword", "completed return choice");
                    let completed = root(&choice, viewer).expect("completed recipient root");
                    if answer {
                        object_in(&completed, None, ZoneKind::Battlefield, SWORD);
                    } else {
                        object_in(&completed, Some(A), ZoneKind::Graveyard, SWORD);
                    }
                    assert_eq!(elf_stats(&completed), if answer { (2, 3) } else { (1, 1) });
                }
            }
        }
    }
}
