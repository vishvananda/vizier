//! A payment belongs to the first resolution. Modes and targets belong to
//! the separately stacked trigger and are public when announced.
use crate::common::{issued, pass, submit, wire_pack};
use crate::knight::{resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{GameInt, ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup, SemanticTriggerCapture, SimulationError,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

pub(super) fn position(
    source: &str,
    rows: &[(&str, PlayerId, ZoneKind)],
    lands: usize,
) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let cards = rows
        .iter()
        .copied()
        .chain(std::iter::repeat_n(
            (FOREST, A, ZoneKind::Battlefield),
            lands,
        ))
        .chain(
            [A, B]
                .into_iter()
                .flat_map(|player| std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4)),
        )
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
    both(&game);
    (game, id)
}

pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    game.state().active_instance().players[&player].life.get()
}

pub(super) fn both(game: &MagicEngine) {
    for viewer in [A, B] {
        let local = root(game, viewer).expect("public root");
        assert_eq!(life(&local, A), life(game, A));
        assert_eq!(life(&local, B), life(game, B));
    }
}

pub(super) fn chooser(game: &MagicEngine) -> MagicEngine {
    assert!(matches!(
        root(game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    root(game, A).expect("chooser root")
}

pub(super) fn resume(game: &mut MagicEngine, command: &MagicCommand) -> MagicOutcome {
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, command)
}

fn pay(game: &MagicEngine, times: usize) -> MagicCommand {
    let pending = game.pending_payment().unwrap();
    assert_eq!(pending.authority, A);
    assert!(pending.sources.len() >= times);
    MagicCommand::ChoosePayment {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        choice: ManaPaymentChoice::Pay(PaymentSelection {
            sources: pending.sources[..times].to_vec(),
            ..PaymentSelection::default()
        }),
    }
}

/// Exercise the payment prompt on a rebuilt root and reach the same mode
/// decision from the original engine. Neither a fourth unit nor an empty
/// receipt is a legal positive payment.
pub(super) fn pay_twice(game: &mut MagicEngine, id: &mut u64) {
    both(game);
    committed(&pass(game, id));
    let outcome = pass(game, id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedPayment(_)
        ),
        "{outcome:?}"
    );
    let mut local = chooser(game);
    for times in [0, 4] {
        let mut copy = local.clone();
        let command = pay(&copy, times);
        let mut id = copy.pending_command_id().unwrap().0;
        let before = copy.state().canonical_hash();
        assert!(matches!(
            submit(&mut copy, &mut id, A, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(before, copy.state().canonical_hash());
    }
    let mut decline = local.clone();
    let payment = decline.pending_payment().unwrap();
    committed(&resume(
        &mut decline,
        &MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Cancel,
        },
    ));
    assert!(decline.pending_mode_decision().is_none());
    both(&decline);
    for engine in [&mut local, game] {
        let command = pay(engine, 2);
        let outcome = resume(engine, &command);
        assert!(
            matches!(
                outcome,
                MagicOutcome::SuspendedModes(_) | MagicOutcome::Committed(_)
            ),
            "{outcome:?}"
        );
        let pending = engine.pending_mode_decision().expect("paid trigger");
        assert_eq!((pending.minimum, pending.maximum), (0, 2));
        assert!(!pending.allow_repetition);
        assert!(pending.choose_modes(vec![ModeId(2), ModeId(2)]).is_none());
        assert!(
            pending
                .choose_modes(vec![ModeId(1), ModeId(2), ModeId(3)])
                .is_none()
        );
    }
}

/// The decision and the captured count must agree even after a wire trip.
pub(super) fn check_prompt(game: &MagicEngine) {
    let pending = game.pending_mode_decision().unwrap();
    for modes in [
        vec![ModeId(2), ModeId(2)],
        vec![ModeId(1), ModeId(2), ModeId(3)],
    ] {
        let mut host = game.clone();
        let mut id = host.pending_command_id().unwrap().0;
        let command = MagicCommand::ChooseModes {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            modes,
        };
        let before = host.state().canonical_hash();
        assert!(matches!(
            submit(&mut host, &mut id, A, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(host.state().canonical_hash(), before);
        assert_eq!(host.pending_mode_decision().unwrap(), pending);
    }
    for viewer in [A, B] {
        let mut local = root(game, viewer).expect("public mode announcement");
        let pending = local.pending_mode_decision().unwrap();
        assert_eq!(pending.maximum, 2);
        assert_eq!(pending.authority, A);
        committed(&resume(&mut local, &pending.choose_none().unwrap()));
        resolve(&mut local, &mut 800);
        assert_eq!((life(&local, A), life(&local, B)), (20, 20));

        assert!(
            root_with_graph(game, viewer, |graph| {
                graph.pending_modes.as_mut().unwrap().maximum = 3;
            })
            .is_err()
        );
        for count in [0, 4] {
            assert!(
                root_with_graph(game, viewer, |graph| {
                    let trigger = graph
                        .stack
                        .last_mut()
                        .unwrap()
                        .references
                        .triggered
                        .as_mut()
                        .unwrap();
                    assert_eq!(
                        trigger.captures,
                        [SemanticTriggerCapture::Integer(GameInt::new(2))]
                    );
                    trigger.captures = vec![SemanticTriggerCapture::Integer(GameInt::new(count))];
                })
                .is_err()
            );
        }
    }
}

pub(super) fn modes(game: &mut MagicEngine, ordinals: &[u32]) {
    let pending = game.pending_mode_decision().unwrap();
    let choose = pending
        .choose_modes(ordinals.iter().copied().map(ModeId).collect())
        .unwrap();
    let outcome = resume(game, &choose);
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
}

pub(super) fn resolve_both(game: &MagicEngine, totals: (i64, i64)) {
    for viewer in [A, B] {
        assert!(
            root_with_graph(game, viewer, |graph| {
                let entry = &mut graph.stack.last_mut().unwrap().references;
                entry.triggered.as_mut().unwrap().captures =
                    vec![SemanticTriggerCapture::Integer(GameInt::new(1))];
            })
            .is_err()
        );
        let mut local = root(game, viewer).expect("announced trigger");
        resolve(&mut local, &mut 900);
        assert_eq!((life(&local, A), life(&local, B)), totals);
    }
}
