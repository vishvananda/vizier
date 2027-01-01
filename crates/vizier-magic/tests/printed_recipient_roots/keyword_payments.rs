//! Shared puzzle setup and priority progression for keyword-cost tests.
use crate::common::{pass, submit, wire_pack};
use crate::knight::object_in;
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

pub(super) fn puzzle(source: &str, rows: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let cards = rows
        .iter()
        .copied()
        .chain(
            [A, B]
                .into_iter()
                .flat_map(|owner| std::iter::repeat_n((ISLAND, owner, ZoneKind::Library), 5)),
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
        MatchId([96; 16]),
        [96; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, PhaseKind::PrecombatMain, None);
    (game, id)
}

pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn advance(game: &mut MagicEngine, id: &mut u64, phase: PhaseKind, step: Option<StepKind>) {
    for _ in 0..32 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == phase && flow.flow().turn.step == step {
            return;
        }
        committed(&pass(game, id));
    }
    panic!("did not reach {phase:?} {step:?}");
}

pub(super) fn attack(game: &mut MagicEngine, id: &mut u64, attacker: &str) {
    advance(
        game,
        id,
        PhaseKind::Combat,
        Some(StepKind::DeclareAttackers),
    );
    let object = object_in(game, None, ZoneKind::Battlefield, attacker);
    committed(&submit(
        game,
        id,
        A,
        MagicCommand::DeclareAttackers {
            attackers: vec![object],
            defender: B,
            bands: Vec::new(),
            attacker_defenders: Vec::new(),
        },
    ));
}

pub(super) fn unblocked(game: &mut MagicEngine, id: &mut u64) {
    advance(game, id, PhaseKind::Combat, Some(StepKind::DeclareBlockers));
    if !matches!(
        game.state().active_flow_context().unwrap().flow().priority,
        PriorityState::Window { .. }
    ) {
        committed(&submit(
            game,
            id,
            B,
            MagicCommand::DeclareBlockers { blocks: Vec::new() },
        ));
    }
    advance(game, id, PhaseKind::PostcombatMain, None);
}
