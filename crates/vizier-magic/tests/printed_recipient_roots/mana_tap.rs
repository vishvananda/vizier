//! Fixtures for printed mana activation observers.
use crate::common::{issued, pass, wire_pack};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
pub(super) const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
pub(super) const RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";

pub(super) fn fixture(source: &str, rows: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let cards = rows
        .iter()
        .copied()
        .chain(
            [A, B]
                .into_iter()
                .flat_map(|player| std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4)),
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
        MatchId([81; 16]),
        [81; 32],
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
            break;
        }
        committed(&pass(&mut game, &mut id));
    }
    (game, id)
}

#[track_caller]
pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn permanent(game: &MagicEngine, player: PlayerId, oracle: &str) -> ObjectId {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .find(|(_, row)| {
            matches!(&row.role, ObjectRole::Permanent(state) if state.base_controller == player)
                && row
                    .representation
                    .card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                    == Some(definition)
        })
        .expect("printed permanent")
        .0
}

pub(super) fn activate(game: &mut MagicEngine, id: &mut u64, player: PlayerId, oracle: &str) {
    let source = permanent(game, player, oracle);
    committed(&issued(
        game,
        id,
        player,
        &MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        },
    ));
}
