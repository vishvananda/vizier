//! The two printed costs use the same Boolean offer and hidden zone moves.
use crate::{common, knight};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, PhaseKind, PriorityState, StepKind, TurnPlayer, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
pub(crate) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

pub(crate) fn setup(
    source: &str,
    printed: &str,
    hand: usize,
    steal: Option<&str>,
) -> (MagicEngine, u64) {
    let pack = common::wire_pack(source);
    let mut rows = vec![(printed, A, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 5));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Hand), hand));
    if let Some(aura) = steal {
        rows.push((aura, B, ZoneKind::Hand));
        rows.extend(std::iter::repeat_n((ISLAND, B, ZoneKind::Battlefield), 2));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 10));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([78; 16]),
        [78; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, A, PhaseKind::PrecombatMain, None);
    roots(&game, 0);
    let object = knight::object_in(&game, Some(A), ZoneKind::Hand, printed);
    let mut outcome = common::issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        id = game.pending_command_id().unwrap().0;
        outcome = common::issued_payment(&mut game, &payment, ClientCommandId(id));
        id += 1;
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    knight::resolve(&mut game, &mut id);
    (game, id)
}

pub(crate) fn advance(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    phase: PhaseKind,
    step: Option<StepKind>,
) {
    for _ in 0..64 {
        let flow = game.state().active_flow_context().unwrap();
        let current = flow.flow();
        let TurnPlayer::Active(active) = current.turn.player else {
            panic!("active turn");
        };
        if (active, current.turn.phase, current.turn.step) == (player, phase, step) {
            return;
        }
        let outcome = if matches!(current.priority, PriorityState::Window { .. }) {
            common::pass(game, id)
        } else {
            assert_eq!(current.turn.step, Some(StepKind::DeclareAttackers));
            common::submit(
                game,
                id,
                active,
                MagicCommand::DeclareAttackers {
                    attackers: vec![],
                    attacker_defenders: vec![],
                    defender: if active == A { B } else { A },
                    bands: vec![],
                },
            )
        };
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("turn boundary was not reached");
}

pub(crate) fn roots(game: &MagicEngine, count: usize) {
    for viewer in [A, B] {
        let copy = knight::root_with_graph(game, viewer, |graph| {
            let hidden = graph
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .filter(|row| row.representation.is_face_down())
                .collect::<Vec<_>>();
            assert_eq!(hidden.len(), count);
            for row in hidden {
                assert!(row.representation.card_definition().is_none());
            }
        })
        .unwrap();
        for player in [A, B] {
            assert_eq!(
                common::region(&copy, player, ZoneKind::Hand).len(),
                common::region(game, player, ZoneKind::Hand).len()
            );
        }
    }
}

fn answer(game: &mut MagicEngine, accept: bool) -> u64 {
    let pending = game.pending_value_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (A, A));
    let mut id = game.pending_command_id().unwrap().0;
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value: DecisionValue::Bool(accept),
    };
    assert!(matches!(
        common::issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    id
}

/// Each independent recipient can play forward from public priority. At
/// the private wait only the payer receives an executable continuation.
pub(crate) fn offer(game: &mut MagicEngine, id: &mut u64, old: usize, hand: usize) {
    advance(game, id, A, PhaseKind::Beginning, Some(StepKind::Upkeep));
    roots(game, old);
    for viewer in [A, B] {
        let mut copy = knight::root(game, viewer).unwrap();
        let mut next = 100;
        ask(&mut copy, &mut next);
        answer(&mut copy, true);
        assert_eq!(common::region(&copy, A, ZoneKind::Hand).len(), old);
        roots(&copy, hand);
    }
    ask(game, id);
    assert!(matches!(
        knight::root(game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut decline = knight::root(game, A).unwrap();
    answer(&mut decline, false);
    assert_eq!(common::region(&decline, A, ZoneKind::Hand).len(), hand);
    roots(&decline, old);
    *id = answer(game, true);
    assert_eq!(common::region(game, A, ZoneKind::Hand).len(), old);
    roots(game, hand);
}

fn ask(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(common::pass(game, id), MagicOutcome::Committed(_)));
    let outcome = common::pass(game, id);
    // A pass can commit the start of resolution before the choice.
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{outcome:?}"
    );
    let pending = game
        .pending_value_decision()
        .expect("resolution must wait for a value");
    assert_eq!((pending.player, pending.authority), (A, A));
}
