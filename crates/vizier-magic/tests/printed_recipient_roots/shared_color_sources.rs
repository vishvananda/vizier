//! A colored instant on the stack and a permanent of a different color.
use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationError, Target, ViewerProjection,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub(super) const WASTES: &str = "05d24b0c-904a-46b6-b42a-96a4d91a0dd4";

pub(super) fn puzzle(source: &str, rows: &[(&str, PlayerId, ZoneKind)]) -> MagicEngine {
    let pack = wire_pack(source);
    let cards = rows
        .iter()
        .copied()
        .chain([(BEARS, A, ZoneKind::Library), (BEARS, B, ZoneKind::Library)])
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let game = MagicEngine::new_puzzle(
        MatchId([161; 16]),
        [161; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    both(&game, 20);
    game
}

pub(super) fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    let flow = game.state().active_flow_context().unwrap();
    flow.instance().players[&player].life.get()
}

pub(super) fn both(game: &MagicEngine, expected: i64) {
    assert_eq!(life(game, B), expected);
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("wire and independent recipient root");
        assert_eq!(life(&copy, B), expected);
        assert_eq!(life(&copy, A), 20);
    }
}

pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn waiting(game: &MagicEngine, player: PlayerId) -> MagicEngine {
    let other = if player == A { B } else { A };
    match root(game, other) {
        Ok(copy) => {
            if let Some(choice) = copy.pending_object_choice_decision() {
                assert_eq!(choice.authority, player);
            }
            if let Some(choice) = copy.pending_target_decision() {
                assert_eq!(choice.authority, player);
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer view: {error:?}"),
    }
    root(game, player).expect("deciding recipient root")
}

pub(super) fn pay(game: &mut MagicEngine, id: &mut u64, outcome: &MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        *id = game.pending_command_id().unwrap().0;
        committed(&issued_payment(game, payment, ClientCommandId(*id)));
        *id += 1;
    } else {
        committed(outcome);
    }
}

pub(super) fn cast_bolt(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    let object = object_in(game, Some(player), ZoneKind::Hand, BOLT);
    let outcome = issued(game, id, player, &MagicCommand::CastSpell { object });
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("targeting a player: {outcome:?}");
    };
    let command = choice.choose_single(Target::Player(B)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, player, &command);
    pay(game, id, &outcome);
    committed(&pass(game, id));
}

pub(super) fn activate(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    oracle: &str,
    ability_ordinal: u32,
) {
    let source = object_in(game, None, ZoneKind::Battlefield, oracle);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal,
        },
    };
    let outcome = issued(game, id, player, &command);
    pay(game, id, &outcome);
}

pub(super) fn priority_round(game: &mut MagicEngine, id: &mut u64) {
    committed(&pass(game, id));
    let outcome = pass(game, id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{outcome:?}"
    );
}

fn choose_bolt(game: &mut MagicEngine, player: PlayerId, id: &mut u64) {
    let spell = object_in(game, None, ZoneKind::Stack, BOLT);
    let decoy = object_in(game, None, ZoneKind::Battlefield, BEARS);
    let pending = game.pending_object_choice_decision().unwrap();
    assert_eq!(pending.authority, player);
    assert_eq!(pending.candidates, [spell]);
    assert!(pending.choose(decoy).is_none());
    *id = game.pending_command_id().unwrap().0;
    let forged = MagicCommand::ChooseObject {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        object: decoy,
    };
    let mut rejected = game.clone();
    let before = rejected.state().clone();
    // An already public object may translate, but it cannot pass the
    // current prompt's eligibility check.
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let translated = rejected
        .player_view_action_for_command(&mut projection, player, &forged)
        .and_then(|action| {
            rejected.player_view_dispatch(
                &mut projection,
                &action,
                ActorId(100 + u64::from(player.0)),
                ClientCommandId(*id),
            )
        });
    match translated {
        Ok((meta, command)) => {
            assert_eq!(command, forged);
            assert!(matches!(
                rejected.submit(meta, command),
                MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
            ));
        }
        Err(error) => assert_eq!(error, SimulationError::InvalidAction),
    }
    assert_eq!(rejected.state(), &before);
    let mut rejected = game.clone();
    assert!(matches!(
        submit(&mut rejected, id, player, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
    ));
    assert_eq!(rejected.state(), &before);
    committed(&issued(game, id, player, &pending.choose(spell).unwrap()));
}

/// Replay both recipients from priority. At the choice the observer keeps
/// no authority. Replace the offered spell with a real, ineligible handle.
pub(super) fn protect_bolt(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    expected: i64,
) {
    for viewer in [A, B] {
        let mut copy = root(game, viewer).unwrap();
        let mut next = 100;
        priority_round(&mut copy, &mut next);
        choose_bolt(&mut copy, player, &mut next);
        resolve(&mut copy, &mut next);
        assert_eq!(life(&copy, B), expected);
    }
    priority_round(game, id);
    let mut copy = waiting(game, player);
    assert!(matches!(
        root_with_graph(game, player, |graph| {
            let choice = graph.pending_object_choice.as_mut().unwrap();
            assert_eq!(choice.candidates.len(), 1);
            choice.candidates[0] = graph.battlefield[0].handle;
        }),
        Err(SimulationError::InvalidObservation)
    ));
    assert!(matches!(
        root_with_graph(game, player, |graph| {
            graph.pending_object_choice.as_mut().unwrap().explicit_look = true;
        }),
        Err(SimulationError::InvalidObservation)
    ));
    let mut next = copy.pending_command_id().unwrap().0;
    choose_bolt(&mut copy, player, &mut next);
    resolve(&mut copy, &mut next);
    assert_eq!(life(&copy, B), expected);
    choose_bolt(game, player, id);
    both(game, expected);
    resolve(game, id);
    both(game, expected);
}
