//! The resolution choice survives sacrificing its source. A separate
//! activation of the same permanent has the opposite creature restriction.
use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_content_magic::CounterKind;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationError, Target, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MINE: &str = "33510024-b1ff-428a-8ccd-2ca2a332d53c";
const NODE: &str = "3b30f043-aa79-4262-b13f-6cd794b1920b";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn charges(game: &MagicEngine) -> i64 {
    let node = permanent(game, NODE);
    let flow = game.state().active_flow_context().unwrap();
    let (_, object) = flow.objects().find(|(id, _)| *id == node).unwrap();
    object
        .counters
        .get(&counter_kind_id(CounterKind::Charge))
        .map_or(0, |amount| amount.get())
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn private_wait(game: &MagicEngine) -> MagicEngine {
    let observer = root_with_graph(game, B, |graph| {
        assert!(graph.is_private_wait_for(B));
        assert_eq!(graph.decision_control.unwrap().authority, A);
    });
    assert!(matches!(
        observer,
        Err(SimulationError::IncompleteKnowledge)
    ));
    root(game, A).expect("authority root")
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    committed(&issued_payment(game, &payment, command));
    *id = command.0 + 1;
}

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("gremlin_mine.jsonl"));
    let mut rows = vec![
        (MINE, A, ZoneKind::Battlefield),
        (MINE, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (MEMNITE, B, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (NODE, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        MatchId([43; 16]),
        [43; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        committed(&pass(&mut game, &mut id));
    }
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    // Cast the artifact to obtain its six printed entry counters.
    let command = MagicCommand::CastSpell {
        object: object_in(&game, Some(A), ZoneKind::Hand, NODE),
    };
    let outcome = issued(&mut game, &mut id, A, &command);
    if let MagicOutcome::SuspendedPayment(_) = outcome {
        private_wait(&game);
        pay(&mut game, &mut id);
    } else {
        committed(&outcome);
    }
    committed(&pass(&mut game, &mut id));
    committed(&pass(&mut game, &mut id));
    assert_eq!(charges(&game), 6);
    (game, id)
}

fn target(game: &mut MagicEngine, id: &mut u64, ordinal: u32) -> MagicOutcome {
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, A);
    let node = Target::Object(permanent(game, NODE));
    let creature = Target::Object(permanent(game, MEMNITE));
    let (legal, illegal) = if ordinal == 0 {
        (creature, node)
    } else {
        (node, creature)
    };
    assert!(decision.choose_single(illegal).is_none());
    let command = decision.choose_single(legal).unwrap();
    *id = game.pending_command_id().unwrap().0;
    issued(game, id, A, &command)
}

fn activate(game: &mut MagicEngine, id: &mut u64, ordinal: u32) {
    let before = charges(game);
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        assert_eq!(charges(&copy), before);
    }
    let activation = AbilityActivation {
        source: permanent(game, MINE),
        ability_ordinal: ordinal,
    };
    let outcome = issued(game, id, A, &MagicCommand::ActivateAbility { activation });
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    let mut restored = private_wait(game);
    let mut next = restored.pending_command_id().unwrap().0;
    let trial = target(&mut restored, &mut next, ordinal);
    let outcome = target(game, id, ordinal);
    if let MagicOutcome::SuspendedPayment(_) = outcome {
        assert!(matches!(trial, MagicOutcome::SuspendedPayment(_)));
        let mut copy = private_wait(game);
        pay(&mut copy, &mut next);
        object_in(&copy, Some(A), ZoneKind::Graveyard, MINE);
        pay(game, id);
    } else {
        committed(&trial);
        committed(&outcome);
    }
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Graveyard, MINE);
        assert_eq!(charges(&copy), before);
    }
    committed(&pass(game, id));
}

fn remove(game: &mut MagicEngine, count: u16, maximum: u16) -> u64 {
    let decision = game.pending_value_decision().unwrap();
    assert_eq!((decision.player, decision.authority), (A, A));
    let options: Vec<_> = (0..=maximum).map(DecisionValue::VoteOption).collect();
    assert_eq!(decision.candidates, options);
    let labels: Vec<_> = (0..=maximum).map(|n| n.to_string()).collect();
    assert_eq!(game.project(A).value_choice.unwrap().labels, labels);
    assert!(game.project(B).value_choice.is_none());
    let command = MagicCommand::ChooseValue {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        value: DecisionValue::VoteOption(count),
    };
    let mut id = game.pending_command_id().unwrap().0;
    let mut trial = game.clone();
    let mut trial_id = id;
    let before = trial.state().canonical_hash();
    let excessive = MagicCommand::ChooseValue {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        value: DecisionValue::VoteOption(maximum + 1),
    };
    assert!(matches!(
        submit(&mut trial, &mut trial_id, A, excessive),
        MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
    ));
    assert_eq!(trial.state().canonical_hash(), before);
    let before = charges(game);
    committed(&issued(game, &mut id, A, &command));
    assert_eq!(charges(game), before - i64::from(count));
    object_in(game, Some(A), ZoneKind::Graveyard, MINE);
    id
}

fn resolve_to_count(game: &mut MagicEngine, id: &mut u64) {
    // The pass commits the prefix. The scalar decision stays on the
    // resolution cursor and its answer resumes that command.
    committed(&pass(game, id));
    let decision = game.pending_value_decision().expect("charge count");
    assert_eq!((decision.player, decision.authority), (A, A));
    assert!(game.pending_command_id().is_some());
}

#[test]
fn charge_removal_rebuilds_only_the_controllers_offer() {
    let (mut game, mut id) = fixture();
    activate(&mut game, &mut id, 1);
    resolve_to_count(&mut game, &mut id);
    let restored = private_wait(&game);
    let forged = root_with_graph(&game, A, |graph| {
        let choice = graph.pending_value_choice.as_mut().unwrap();
        choice.candidates.push(DecisionValue::VoteOption(5));
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    for count in [0, 2, 4] {
        remove(&mut restored.clone(), count, 4);
    }
    id = remove(&mut game, 4, 4);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        assert_eq!(charges(&copy), 2);
        object_in(&copy, Some(A), ZoneKind::Graveyard, MINE);
    }

    // The second Mine sees two remaining counters, so three is illegal
    // even though it is below the printed limit of four.
    activate(&mut game, &mut id, 1);
    resolve_to_count(&mut game, &mut id);
    let mut restored = private_wait(&game);
    remove(&mut restored, 1, 2);
    remove(&mut game, 2, 2);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        assert_eq!(charges(&copy), 0);
        assert_eq!(
            crate::common::region(&copy, A, ZoneKind::Graveyard).len(),
            2
        );
    }
}

#[test]
fn damage_resolves_from_sacrificed_source_in_both_roots() {
    let (mut game, mut id) = fixture();
    activate(&mut game, &mut id, 0);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = id;
        committed(&pass(&mut copy, &mut next));
        object_in(&copy, Some(B), ZoneKind::Graveyard, MEMNITE);
        assert_eq!(charges(&copy), 6);
    }
    committed(&pass(&mut game, &mut id));
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Graveyard, MINE);
        object_in(&copy, Some(B), ZoneKind::Graveyard, MEMNITE);
    }
}
