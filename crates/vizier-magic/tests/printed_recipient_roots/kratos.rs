//! The same printed controller gets experience from a declaration and a death.
use crate::common::{issued, pass, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, ViewerProjection, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const KRATOS: &str = "c000d5c3-5b0c-4c5c-9919-76640da0a1e4";
const HAZORET: &str = "2c6934b6-67c4-457a-ae8f-59914fd8f256";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture(hazoret: PlayerId) -> MagicEngine {
    let pack = wire_pack(include_str!("kratos.jsonl"));
    let mut rows = vec![
        (A, KRATOS, ZoneKind::Battlefield),
        (hazoret, HAZORET, ZoneKind::Battlefield),
        (B, BEARS, ZoneKind::Battlefield),
        (A, PLAINS, ZoneKind::Battlefield),
    ];
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((owner, PLAINS, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(owner, oracle, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([98; 16]),
        [98; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn experience(game: &MagicEngine, expected: i64) {
    for (player, amount) in [(A, expected), (B, 0)] {
        let state = game.state().active_instance().players.get(&player).unwrap();
        let actual = state
            .counters
            .get(&counter_kind_id(CounterKind::Experience))
            .map_or(0, |count| count.get());
        assert_eq!(actual, amount, "{player:?}");
    }
}

fn advance(game: &mut MagicEngine, id: &mut u64, step: StepKind) {
    for _ in 0..16 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.step == Some(step) && !matches!(flow.priority, PriorityState::Window { .. }) {
            return;
        }
        let result = pass(game, id);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    panic!("did not reach {step:?}");
}

fn declare(game: &mut MagicEngine, id: &mut u64, attackers: &[&str]) {
    let command = MagicCommand::DeclareAttackers {
        attackers: attackers.iter().map(|name| permanent(game, name)).collect(),
        attacker_defenders: vec![],
        defender: B,
        bands: vec![],
    };
    let result = issued(game, id, A, &command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn check_experience_trigger(game: &MagicEngine, before: i64) {
    for viewer in [A, B] {
        let mut copy = root(game, viewer).expect("stacked experience trigger");
        experience(&copy, before);
        let mut next = 1000;
        resolve(&mut copy, &mut next);
        experience(&copy, before + 1);
    }
}

fn choose_bears(game: &mut MagicEngine) {
    let decision = game.pending_target_decision().expect("end step target");
    assert_eq!(decision.authority, A);
    assert!(decision.choose_single(Target::Player(B)).is_none());
    let land = Target::Object(permanent(game, PLAINS));
    assert!(decision.choose_single(land).is_none());
    let bear = permanent(game, BEARS);
    let command = decision.choose_single(Target::Object(bear)).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    resolve(game, &mut id);
    experience(game, 1);
    let current = game.current_characteristics(bear).unwrap();
    assert_eq!(current.power.unwrap().get(), 3);
    assert_eq!(current.toughness.unwrap().get(), 3);
}

#[test]
fn one_declaration_two_gods_then_target_an_opponents_creature() {
    let mut game = fixture(A);
    let mut id = 1;
    for viewer in [A, B] {
        experience(&root(&game, viewer).unwrap(), 0);
    }
    advance(&mut game, &mut id, StepKind::DeclareAttackers);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        declare(&mut copy, &mut next, &[KRATOS, HAZORET]);
        resolve(&mut copy, &mut next);
        experience(&copy, 1);
    }
    declare(&mut game, &mut id, &[KRATOS, HAZORET]);
    check_experience_trigger(&game, 0);
    resolve(&mut game, &mut id);
    advance(&mut game, &mut id, StepKind::DeclareBlockers);
    let command = MagicCommand::DeclareBlockers { blocks: vec![] };
    assert!(matches!(
        issued(&mut game, &mut id, B, &command),
        MagicOutcome::Committed(_)
    ));
    for _ in 0..16 {
        if game.pending_target_decision().is_some() {
            break;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{outcome:?}"
        );
    }
    experience(&game, 1);
    let mut owner = root(&game, A).expect("chooser root");
    match root(&game, B) {
        Ok(observer) => {
            if let Some(wait) = observer.pending_target_decision() {
                assert_eq!(wait.authority, A);
                let target = Target::Object(permanent(&observer, BEARS));
                let choice = wait.choose_single(target).unwrap();
                let mut projection = ViewerProjection::for_player_view(B, 7);
                assert!(
                    observer
                        .player_view_action_for_command(&mut projection, B, &choice)
                        .is_err()
                );
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer root: {error:?}"),
    }
    choose_bears(&mut owner);
    choose_bears(&mut game);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        experience(&copy, 1);
        let bear = copy
            .current_characteristics(permanent(&copy, BEARS))
            .unwrap();
        assert_eq!(bear.power.unwrap().get(), 3);
    }
}

#[test]
fn dying_source_uses_its_last_controller_in_both_roots() {
    let mut game = fixture(B);
    let mut id = 1;
    advance(&mut game, &mut id, StepKind::DeclareAttackers);
    declare(&mut game, &mut id, &[KRATOS]);
    resolve(&mut game, &mut id);
    advance(&mut game, &mut id, StepKind::DeclareBlockers);
    let command = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment {
            attacker: permanent(&game, KRATOS),
            blocker: permanent(&game, HAZORET),
        }],
    };
    assert!(matches!(
        issued(&mut game, &mut id, B, &command),
        MagicOutcome::Committed(_)
    ));
    // Pass the post-block window into combat damage. Hazoret is indestructible.
    resolve(&mut game, &mut id);
    object_in(&game, Some(A), ZoneKind::Graveyard, KRATOS);
    check_experience_trigger(&game, 1);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Graveyard, KRATOS);
        experience(&copy, 2);
    }
}
