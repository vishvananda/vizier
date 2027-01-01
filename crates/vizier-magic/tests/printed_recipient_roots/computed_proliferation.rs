//! Public entry receipts and the private continuation of a counted action.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

pub(super) fn fixture(source: &str, rows: &[(&str, ZoneKind, u32)]) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let cards = rows
        .iter()
        .map(|&(oracle, zone, counters)| (oracle, zone, counters, A))
        .chain(std::iter::repeat_n((BEAR, ZoneKind::Library, 0, B), 4))
        .map(|(oracle, zone, plus_one_counters, owner)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [17; 32],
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
    {
        committed(&pass(&mut game, &mut id));
    }
    (game, id)
}

pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn power(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}

pub(super) fn resolve(
    game: &mut MagicEngine,
    id: &mut u64,
    command: &MagicCommand,
) -> MagicOutcome {
    let outcome = issued(game, id, A, command);
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        committed(&issued_payment(game, payment, ClientCommandId(*id)));
        *id += 1;
    } else {
        committed(&outcome);
    }
    committed(&pass(game, id));
    pass(game, id)
}

pub(super) fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) -> MagicOutcome {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    resolve(game, id, &MagicCommand::CastSpell { object })
}

pub(super) fn waiting(game: &MagicEngine, completed: i64, remaining: i64) -> MagicEngine {
    let copy = root_with_graph(game, A, |graph| {
        let pending = graph.pending_proliferate.as_ref().unwrap();
        assert_eq!(pending.decision_player, A);
        assert_eq!(
            (pending.completed, pending.remaining),
            (completed, remaining)
        );
        assert!(graph.pending_object_group.is_none());
        assert!(graph.resolution_progress.is_some());
    })
    .expect("chooser can resume the captured count");
    assert!(matches!(
        root_with_graph(game, B, |graph| {
            assert!(graph.pending_proliferate.is_none());
            assert!(graph.resolution_progress.is_none());
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
    for invalid in [0, remaining + 1, remaining - 1] {
        assert!(matches!(
            root_with_graph(game, A, |graph| {
                graph.pending_proliferate.as_mut().unwrap().remaining = invalid;
            }),
            Err(SimulationError::InvalidObservation)
        ));
    }
    assert!(matches!(
        root_with_graph(game, A, |graph| {
            graph.pending_proliferate.as_mut().unwrap().completed += 1;
        }),
        Err(SimulationError::InvalidObservation)
    ));
    assert!(matches!(
        root_with_graph(game, A, |graph| graph.resolution_progress = None),
        Err(SimulationError::InvalidObservation)
    ));
    copy
}

pub(super) fn answer(game: &mut MagicEngine, cards: &[&str], more: bool) {
    let pending = game.pending_proliferate_decision().unwrap();
    let objects = cards
        .iter()
        .map(|oracle| object_in(game, None, ZoneKind::Battlefield, oracle))
        .collect();
    let command = pending.choose(objects, Vec::new()).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    if more {
        assert!(matches!(&outcome, MagicOutcome::SuspendedProliferate(_)));
        let next = game.pending_proliferate_decision().unwrap();
        assert_ne!(
            (pending.id, pending.expected_revision),
            (next.id, next.expected_revision)
        );
    } else {
        committed(&outcome);
        assert!(game.open_decision().is_none());
    }
}

pub(super) fn settled(game: &MagicEngine, oracle: &str, expected: i64) {
    assert_eq!(power(game, oracle), expected);
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("ordinary priority");
        assert!(copy.open_decision().is_none());
        assert_eq!(power(&copy, oracle), expected);
    }
}
