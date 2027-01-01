//! Shared initial position and recipient checks for printed damage observers.
use crate::common::{pass, view_roundtrip_and_root, wire_pack};
use crate::knight::object_in;
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

pub(super) fn position(source: &str, entries: &[(&str, PlayerId, ZoneKind)]) -> MagicEngine {
    let pack = wire_pack(source);
    let cards = entries
        .iter()
        .map(|&(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([182; 16]),
        [182; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

pub(super) fn check(game: &MagicEngine, stage: &str) {
    for player in [A, B] {
        view_roundtrip_and_root(game, player, "damage observer", stage);
    }
}

pub(super) fn activate(game: &MagicEngine, oracle: &str) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object_in(game, None, ZoneKind::Battlefield, oracle),
            ability_ordinal: 1,
        },
    }
}
