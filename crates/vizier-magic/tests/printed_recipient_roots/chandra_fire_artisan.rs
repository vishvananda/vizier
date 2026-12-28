//! Printed Chandra actions and trigger choices across serialized recipient roots.
use crate::common::{finish_payment, issued, pass, submit, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CHANDRA: &str = "2867d539-6a63-4fae-aae2-a7fdd4dd9f28";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("chandra_fire_artisan_sources.jsonl"));
    let mut rows = vec![(CHANDRA, A, ZoneKind::Hand), (SHOCK, B, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 4));
    rows.push((MOUNTAIN, B, ZoneKind::Battlefield));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            20,
        ));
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
        MatchId([205; 16]),
        [205; 32],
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
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn cast_chandra(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, MOUNTAIN, 4);
    let object = object_in(game, Some(A), ZoneKind::Hand, CHANDRA);
    let result = submit(game, id, A, MagicCommand::CastSpell { object });
    finish_payment(game, id, result);
    resolve(game, id);
    object_in(game, None, ZoneKind::Battlefield, CHANDRA);
}

#[test]
fn printed_chandra_plus_play_from_exile_survives_both_recipient_roots() {
    let initial = fixture();
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("initial serialized root");
        let mut id = 1000;
        cast_chandra(&mut game, &mut id);
        let chandra = object_in(&game, None, ZoneKind::Battlefield, CHANDRA);
        let command = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: chandra,
                ability_ordinal: 1,
            },
        };
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(A, 7),
            A,
            &command,
        )
        .expect("controller can bind plus ability");
        assert!(matches!(
            issued(&mut game, &mut id, A, &command),
            MagicOutcome::Committed(_)
        ));
        for recipient in [A, B] {
            let mut pending = root(&game, recipient).expect("loyalty ability on stack");
            let mut pending_id = 2000;
            resolve(&mut pending, &mut pending_id);
            let exiled = object_in(&pending, None, ZoneKind::Exile, MOUNTAIN);
            let play = MagicCommand::PlayLand { object: exiled };
            assert!(
                pending
                    .player_view_action_for_command(
                        &mut ViewerProjection::for_player_view(B, 7),
                        B,
                        &play
                    )
                    .is_err()
            );
            pending
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(A, 7),
                    A,
                    &play,
                )
                .expect("controller can bind granted land play");
            assert!(matches!(
                issued(&mut pending, &mut pending_id, A, &play),
                MagicOutcome::Committed(_)
            ));
            let before = pending.state().clone();
            let stale = MagicCommand::PlayLand { object: exiled };
            assert!(matches!(
                submit(&mut pending, &mut pending_id, A, stale),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(
                pending.state(),
                &before,
                "stale exile object must not mutate state"
            );
            for observer in [A, B] {
                let completed = root(&pending, observer).expect("completed land play root");
                object_in(&completed, None, ZoneKind::Battlefield, CHANDRA);
                let flow = completed.state().active_flow_context().unwrap();
                assert_eq!(
                    flow.objects_in(flow.location(ZoneKind::Exile, None).unwrap())
                        .unwrap()
                        .len(),
                    0
                );
            }
        }
    }
}

#[test]
fn printed_chandra_damage_trigger_choice_survives_serialized_root() {
    let mut game = fixture();
    let mut id = 1000;
    cast_chandra(&mut game, &mut id);
    for viewer in [A, B] {
        root(&game, viewer).expect("initial planeswalker root");
    }
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    tap_mana(&mut game, &mut id, B, MOUNTAIN, 1);
    let chandra = object_in(&game, None, ZoneKind::Battlefield, CHANDRA);
    cast_target(&mut game, &mut id, B, SHOCK, chandra);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "{outcome:?}"
    );
    let choice = game
        .pending_target_decision()
        .expect("loyalty removal target");
    assert!(choice.choose_single(Target::Player(A)).is_none());
    assert!(choice.choose_single(Target::Player(B)).is_some());
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut chooser = root(&game, A).expect("controller target root");
    let choice = chooser.pending_target_decision().expect("restored target");
    let command = choice.choose_single(Target::Player(B)).unwrap();
    chooser
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("bind trigger target");
    let mut chooser_id = chooser.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut chooser, &mut chooser_id, A, &command),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let mut resumed = root(&chooser, viewer).expect("placed trigger root");
        let mut resumed_id = 3000;
        resolve(&mut resumed, &mut resumed_id);
        assert_eq!(resumed.state().root_instance().players[&B].life.get(), 18);
        for recipient in [A, B] {
            let done = root(&resumed, recipient).expect("completed trigger root");
            assert_eq!(done.state().root_instance().players[&B].life.get(), 18);
        }
    }
}

fn next_a_main(game: &mut MagicEngine, id: &mut u64) {
    let mut departed = false;
    for _ in 0..200 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        let main = turn.player.active() == Some(A)
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none();
        if departed && main {
            return;
        }
        departed |= !main;
        let result = if turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let attacker = turn.player.active().unwrap();
            submit(
                game,
                id,
                attacker,
                MagicCommand::DeclareAttackers {
                    attackers: vec![],
                    defender: if attacker == A { B } else { A },
                    bands: vec![],
                    attacker_defenders: vec![],
                },
            )
        } else {
            pass(game, id)
        };
        assert!(
            matches!(result, MagicOutcome::Committed(_)),
            "advance: {result:?}"
        );
    }
    panic!("next A main phase");
}

#[test]
fn printed_chandra_ultimate_cost_trigger_and_seven_cards_survive_roots() {
    let mut game = fixture();
    let mut id = 5000;
    cast_chandra(&mut game, &mut id);
    // Three real activations on three different turns supply the seven counters.
    for _ in 0..3 {
        let chandra = object_in(&game, None, ZoneKind::Battlefield, CHANDRA);
        let outcome = submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: chandra,
                    ability_ordinal: 1,
                },
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "plus: {outcome:?}"
        );
        resolve(&mut game, &mut id);
        next_a_main(&mut game, &mut id);
    }
    for viewer in [A, B] {
        root(&game, viewer).expect("before ultimate root");
    }
    let chandra = object_in(&game, None, ZoneKind::Battlefield, CHANDRA);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: chandra,
                ability_ordinal: 2,
            },
        },
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "ultimate: {outcome:?}"
    );
    let choice = game
        .pending_target_decision()
        .expect("cost removal trigger target");
    assert!(choice.choose_single(Target::Player(B)).is_some());
    assert!(choice.choose_single(Target::Player(A)).is_none());
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut chooser = root(&game, A).expect("ultimate trigger chooser root");
    let choice = chooser.pending_target_decision().unwrap();
    let command = choice.choose_single(Target::Player(B)).unwrap();
    chooser
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("bind cost trigger target");
    let mut id = chooser.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut chooser, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let mut branch = root(&chooser, viewer).expect("ultimate and trigger stack root");
        let mut id = 6000;
        resolve(&mut branch, &mut id);
        assert_eq!(branch.state().root_instance().players[&B].life.get(), 13);
        let flow = branch.state().active_flow_context().unwrap();
        let old_exile = flow
            .objects_in(flow.location(ZoneKind::Exile, None).unwrap())
            .unwrap()
            .to_vec();
        assert_eq!(old_exile.len(), 3);
        resolve(&mut branch, &mut id);
        let flow = branch.state().active_flow_context().unwrap();
        let exiled = flow
            .objects_in(flow.location(ZoneKind::Exile, None).unwrap())
            .unwrap();
        assert_eq!(exiled.len(), 10);
        let new_land = *exiled
            .iter()
            .find(|object| !old_exile.contains(object))
            .unwrap();
        let play = MagicCommand::PlayLand { object: new_land };
        branch
            .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &play)
            .expect("bind one of the seven exiled lands");
        assert!(matches!(
            issued(&mut branch, &mut id, A, &play),
            MagicOutcome::Committed(_)
        ));
        object_in(&branch, Some(A), ZoneKind::Graveyard, CHANDRA);
        for observer in [A, B] {
            let completed = root(&branch, observer).expect("ultimate completed root");
            assert_eq!(completed.state().root_instance().players[&B].life.get(), 13);
            let flow = completed.state().active_flow_context().unwrap();
            assert_eq!(
                flow.objects_in(flow.location(ZoneKind::Exile, None).unwrap())
                    .unwrap()
                    .len(),
                9
            );
        }
    }
}
