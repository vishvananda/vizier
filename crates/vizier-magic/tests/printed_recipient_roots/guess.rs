//! Independent recipients for public guesses about hidden facts.
use crate::{common, knight};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    ViewerProjection,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

pub(super) fn puzzle(source: &str, rows: &[(&str, ZoneKind)]) -> MagicEngine {
    let pack = common::wire_pack(source);
    let card = |owner, oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards: Vec<_> = rows.iter().map(|&(id, zone)| card(A, id, zone)).collect();
    for player in [A, B] {
        cards.extend((0..4).map(|_| card(player, FOREST, ZoneKind::Library)));
    }
    let game = MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [73; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    settled(&game);
    game
}

pub(super) fn settled(game: &MagicEngine) {
    for viewer in [A, B] {
        knight::root(game, viewer).expect("independent root");
    }
}

pub(super) fn deciding(game: &MagicEngine, player: PlayerId) -> MagicEngine {
    let other = if player == A { B } else { A };
    assert!(matches!(
        knight::root(game, other),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let copy = knight::root(game, player).expect("independent decision root");
    assert_eq!(
        copy.pending_value_decision().map(|d| d.player),
        game.pending_value_decision().map(|d| d.player)
    );
    copy
}

pub(super) fn respond(
    game: &mut MagicEngine,
    player: PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let mut id = game.pending_command_id().unwrap().0;
    common::issued(game, &mut id, player, command)
}

pub(super) fn answer(game: &mut MagicEngine, player: PlayerId, value: DecisionValue) {
    let pending = game.pending_value_decision().expect("question");
    assert_eq!((pending.player, pending.authority), (player, player));
    assert!(pending.candidates.contains(&value));
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value,
    };
    let fence = game.player_view_fence();
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let issued = game
        .player_view_action_for_command(&mut projection, player, &command)
        .unwrap();
    let id = game.pending_command_id().unwrap();
    let outcome = respond(game, player, &command);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedValueChoice(_)
                | MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
    let before = game.state().canonical_hash();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut projection,
            &issued,
            ActorId(100 + u64::from(player.0)),
            ClientCommandId(id.0)
        )
        .is_err()
    );
    assert_eq!(before, game.state().canonical_hash());
}

pub(super) fn assert_private(game: &MagicEngine, count: usize) {
    let view = game.project(B);
    let owner = view.players.iter().find(|p| p.id == A).unwrap();
    assert_eq!(owner.hand_size as usize, count);
    assert!(owner.hand.is_empty());
    assert!(
        view.zones
            .iter()
            .filter(|z| z.owner == Some(A) && z.kind == ZoneKind::Hand)
            .all(|z| z.cards.is_empty())
    );
}
