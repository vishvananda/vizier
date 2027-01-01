//! Shared priority and payment steps for temporary graveyard grants.
use crate::common;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
pub(super) const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

pub(super) fn fixture(
    source: &str,
    mut rows: Vec<(&str, PlayerId, ZoneKind)>,
) -> (MagicEngine, u64) {
    let pack = common::wire_pack(source);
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
    while !main_phase(&game) {
        committed(&common::pass(&mut game, &mut id));
    }
    views(&game);
    (game, id)
}

pub(super) fn views(game: &MagicEngine) {
    for viewer in [A, B] {
        common::view_roundtrip_and_root(game, viewer, "graveyard grants", "continuation");
    }
}

fn main_phase(game: &MagicEngine) -> bool {
    let flow = game.state().active_flow_context().unwrap().flow();
    flow.turn.phase == PhaseKind::PrecombatMain && flow.turn.step.is_none()
}

pub(super) fn next_main(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    let mut left = false;
    for _ in 0..80 {
        if left && main_phase(game) {
            return;
        }
        left |= !main_phase(game);
        let flow = game.state().active_flow_context().unwrap().flow();
        if flow.turn.step == Some(StepKind::DeclareAttackers)
            && !matches!(flow.priority, PriorityState::Window { .. })
        {
            committed(&common::submit(
                game,
                id,
                player,
                MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    attacker_defenders: Vec::new(),
                    defender: if player == A { B } else { A },
                    bands: Vec::new(),
                },
            ));
        } else {
            committed(&common::pass(game, id));
        }
    }
    panic!("expected next precombat main");
}

pub(super) fn activate(source: ObjectId, ability_ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal,
        },
    }
}

pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn resolve(game: &mut MagicEngine, id: &mut u64) {
    committed(&common::pass(game, id));
    committed(&common::pass(game, id));
    views(game);
}

pub(super) fn pay(game: &mut MagicEngine, id: &mut u64, count: usize) {
    let payment = game.pending_payment().unwrap();
    assert_eq!(payment.sacrifices.len(), count);
    let pending = game.pending_command_id().unwrap();
    committed(&common::issued_payment_with_picks(
        game,
        &payment,
        pending,
        &payment.sacrifices,
    ));
    *id = pending.0 + 1;
    views(game);
}
