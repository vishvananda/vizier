//! Shared test driver for printed resolution evidence costs.
use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{MagicEventKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
pub(super) const ZERO: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
pub(super) const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

pub(super) fn setup(source: &str, mut rows: Vec<(&str, PlayerId, ZoneKind)>) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 8));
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
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId([121; 16]), [121; 32], pack, &setup).unwrap();
    let mut id = 1;
    for _ in 0..16 {
        let context = game.state().active_flow_context().unwrap();
        if context.flow().turn.phase == PhaseKind::PrecombatMain
            && context.flow().turn.step.is_none()
        {
            for viewer in [A, B] {
                root(&game, viewer).expect("initial recipient");
            }
            return (game, id);
        }
        committed(&pass(&mut game, &mut id));
    }
    panic!("precombat priority");
}

pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn pay_spell(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        *id = game.pending_command_id().unwrap().0;
        committed(&issued_payment(game, &payment, ClientCommandId(*id)));
        *id += 1;
    } else {
        committed(&outcome);
    }
}

pub(super) fn wait(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..12 {
        if game.pending_object_group_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("no pending object group");
}

pub(super) fn grave(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, Some(A), ZoneKind::Graveyard, oracle)
}

pub(super) fn reject(game: &MagicEngine, cards: Vec<ObjectId>) {
    let mut trial = game.clone();
    let decision = trial.pending_object_group_decision().unwrap();
    let mut id = trial.pending_command_id().unwrap().0;
    let before = trial.state().canonical_hash();
    let outcome = submit(
        &mut trial,
        &mut id,
        A,
        MagicCommand::ChooseObjectGroup {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            objects: cards,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    assert_eq!(before, trial.state().canonical_hash());
    assert_eq!(decision, trial.pending_object_group_decision().unwrap());
}

pub(super) fn answer(game: &mut MagicEngine, cards: Option<Vec<ObjectId>>) -> u64 {
    let mut id = game.pending_command_id().unwrap().0;
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (A, A));
    assert!(game.pending_object_group_can_cancel());
    let command = match cards {
        Some(cards) => pending.choose(cards).unwrap(),
        None => MagicCommand::DecisionCancellation {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
        },
    };
    let paying = matches!(command, MagicCommand::ChooseObjectGroup { .. });
    let before = game.state().clone();
    let start = game.batches().len();
    committed(&issued(game, &mut id, A, &command));
    let batches = &game.batches()[start..];
    let collections = batches.iter().flat_map(|batch| &batch.events).filter(|event| {
        matches!(&event.kind, MagicEventKind::EvidenceCollected { player, reflexive: None, .. } if *player == A)
    }).count();
    assert_eq!(collections, usize::from(paying));
    assert_eq!(
        &MagicEngine::production_replay_with_pack(before, batches, game.card_pack()).unwrap(),
        game.state()
    );
    id
}

/// Both recipients reconstruct the public trigger before the choice. Once
/// it waits, only the authority receives a playable group continuation.
pub(super) fn decisions(game: &MagicEngine, check: impl Fn(&MagicEngine)) {
    for viewer in [A, B] {
        let mut independent = root(game, viewer).expect("trigger in independent recipient");
        wait(&mut independent, &mut 1);
        assert!(matches!(
            root(&independent, B),
            Err(SimulationError::IncompleteKnowledge)
        ));
        let payer = root(&independent, A).expect("independent payer");
        check(&payer);
    }
}
