//! CR 111.2, 614.1a, 616.1 and 707.2. The choice precedes the entire
//! creation. The copied permanent can belong to another player.
use super::knight::{object_in, root, root_with_graph};
use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ReplacementChoiceKind,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ESIX: &str = "9d22960b-babc-4cf3-b228-d32e13bc6014";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ALARM: &str = "5b2364d7-a811-4595-a1b4-224c70555ffa";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const LIVES: &str = "84dc94b2-95fb-4d53-aaa2-191cb645639f";

fn fixture(other: bool, doubled: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("esix.jsonl"));
    let mut rows = vec![(ESIX, A, ZoneKind::Battlefield)];
    if other {
        rows.extend([
            (CRAB, B, ZoneKind::Battlefield),
            (BEARS, A, ZoneKind::Battlefield),
        ]);
    }
    if doubled {
        rows.push((LIVES, A, ZoneKind::Battlefield));
    }
    rows.extend([(ALARM, A, ZoneKind::Hand); 2]);
    rows.extend([(PLAINS, A, ZoneKind::Battlefield); 4]);
    for owner in [A, B] {
        rows.extend([(BEARS, owner, ZoneKind::Library); 4]);
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            // Neither the tap nor the counter should be copied.
            tapped: oracle == CRAB,
            plus_one_counters: if oracle == CRAB { 1 } else { 0 },
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..16 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        committed(&pass(&mut game, &mut id));
    }
    panic!("did not reach first main phase");
}

#[track_caller]
fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn cast(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, ALARM);
    let result = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = result {
        *id = game.pending_command_id().unwrap().0;
        committed(&issued_payment(game, &payment, ClientCommandId(*id)));
        *id += 1;
    } else {
        committed(&result);
    }
}

fn resolve(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    committed(&pass(game, id));
    pass(game, id)
}

fn decision(game: &MagicEngine, oracle: Option<&str>) -> MagicCommand {
    let pending = game.pending_replacement_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (A, A));
    let option = oracle.map_or(0, |name| {
        let object = object_in(game, None, ZoneKind::Battlefield, name);
        pending
            .options
            .iter()
            .find(|option| option.source == Some(object))
            .unwrap()
            .id
    });
    MagicCommand::ChooseReplacement {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        option,
    }
}

fn answer(game: &mut MagicEngine, id: &mut u64, oracle: Option<&str>) -> MagicOutcome {
    let command = decision(game, oracle);
    *id = game.pending_command_id().unwrap().0;
    issued(game, id, A, &command)
}

fn suspended(game: &MagicEngine, result: &MagicOutcome) {
    let MagicOutcome::SuspendedReplacement(choice) = result else {
        panic!("expected another replacement decision, got {result:?}");
    };
    assert_eq!(game.pending_replacement_decision().as_ref(), Some(choice));
    assert!(matches!(
        root_with_graph(game, B, |graph| {
            assert!(graph.pending);
            assert!(graph.pending_life_gain_replacement.is_none());
            assert_eq!(graph.decision_control.unwrap().authority, A);
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

fn tokens(game: &MagicEngine) -> Vec<(i64, i64)> {
    let flow = game.state().active_flow_context().unwrap();
    let mut stats = Vec::new();
    for (id, state) in flow.objects() {
        if !state.is_token() {
            continue;
        }
        let current = game.current_characteristics(id).unwrap();
        assert_eq!(game.object_owner(id), Some(A));
        assert_eq!(current.controller, Some(A));
        let vizier_magic_wire::state::ObjectRole::Permanent(permanent) = &state.role else {
            panic!("expected a token permanent");
        };
        assert!(!permanent.tapped);
        assert!(state.counters.is_empty());
        stats.push((
            current.power.unwrap().get(),
            current.toughness.unwrap().get(),
        ));
    }
    stats.sort_unstable();
    stats
}

fn check_both(game: &MagicEngine, expected: &[(i64, i64)]) {
    assert_eq!(tokens(game), expected);
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("independent recipient root");
        assert_eq!(tokens(&copy), expected);
    }
}

#[test]
fn creature_choice_is_required_bound_and_reconstructed() {
    let (mut game, mut id) = fixture(true, false);
    check_both(&game, &[]);
    cast(&mut game, &mut id);
    // Both viewers can independently reach the first question from the stack.
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let mut next = 500;
        let result = resolve(&mut branch, &mut next);
        suspended(&branch, &result);
        committed(&answer(&mut branch, &mut next, None));
        assert_eq!(tokens(&branch), [(1, 1); 2]);
    }
    let result = resolve(&mut game, &mut id);
    suspended(&game, &result);
    let prompt = game.pending_replacement_decision().unwrap();
    assert_eq!(prompt.options.len(), 1);
    assert_eq!(
        prompt.options[0].kind,
        ReplacementChoiceKind::MayCopyCreatureTokens
    );
    let mut copy = root(&game, A).expect("optional replacement");
    let mut next = copy.pending_command_id().unwrap().0;
    let result = answer(&mut copy, &mut next, Some(ESIX));
    suspended(&copy, &result);
    committed(&answer(&mut copy, &mut next, Some(BEARS)));
    assert_eq!(tokens(&copy), [(2, 2); 2]);

    // A different answer to the earlier decision is stale. An exact
    // retransmission would instead return its idempotent stored outcome.
    let stale = decision(&game, None);
    let result = answer(&mut game, &mut id, Some(ESIX));
    suspended(&game, &result);
    let prompt = game.pending_replacement_decision().unwrap();
    assert_eq!(prompt.options.len(), 2);
    for creature in [BEARS, CRAB] {
        let model = object_in(&game, None, ZoneKind::Battlefield, creature);
        assert!(prompt.options.iter().any(|option| {
            option.kind == ReplacementChoiceKind::TokenCopyCreature && option.source == Some(model)
        }));
    }
    assert!(tokens(&game).is_empty());
    let decline = decision(&game, None);
    for command in [stale, decline] {
        let mut rejected = game.clone();
        let mut command_id = rejected.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut rejected, &mut command_id, A, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(
            rejected.pending_replacement_decision().as_ref(),
            Some(&prompt)
        );
    }
    for mutation in 0..3 {
        let forged = root_with_graph(&game, A, |graph| {
            let choice = graph.pending_life_gain_replacement.as_mut().unwrap();
            if mutation == 0 {
                choice.options[0] = choice.prior[0];
            } else if mutation == 1 {
                choice.options.remove(0);
                choice.token_kinds.remove(0);
            } else {
                choice.token_kinds[0] = ReplacementChoiceKind::CountMultiplied;
            }
        });
        assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    }
    let mut copy = root(&game, A).expect("mandatory model choice");
    committed(&answer(&mut copy, &mut next, Some(CRAB)));
    assert_eq!(tokens(&copy), [(1, 6); 2]);
    committed(&answer(&mut game, &mut id, Some(CRAB)));
    check_both(&game, &[(1, 6); 2]);
    cast(&mut game, &mut id);
    committed(&resolve(&mut game, &mut id));
    check_both(&game, &[(1, 1), (1, 1), (1, 6), (1, 6)]);
}

#[test]
fn preceding_doubler_survives_both_questions() {
    let (mut game, mut id) = fixture(true, true);
    cast(&mut game, &mut id);
    let result = resolve(&mut game, &mut id);
    suspended(&game, &result);
    let result = answer(&mut game, &mut id, Some(LIVES));
    suspended(&game, &result);
    let mut copy = root(&game, A).unwrap();
    let result = answer(&mut copy, &mut id, Some(ESIX));
    suspended(&copy, &result);
    let mut chosen = root(&copy, A).unwrap();
    committed(&answer(&mut chosen, &mut id, Some(CRAB)));
    check_both(&chosen, &[(1, 6); 4]);
}

#[test]
fn first_event_counts_after_decline_or_without_another_creature() {
    for other in [false, true] {
        let (mut game, mut id) = fixture(other, false);
        cast(&mut game, &mut id);
        let result = resolve(&mut game, &mut id);
        if other {
            suspended(&game, &result);
            committed(&answer(&mut game, &mut id, None));
        } else {
            committed(&result);
        }
        check_both(&game, &[(1, 1); 2]);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            let mut next = 800;
            cast(&mut copy, &mut next);
            committed(&resolve(&mut copy, &mut next));
            assert_eq!(tokens(&copy), [(1, 1); 4]);
        }
    }
}
