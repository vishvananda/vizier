//! Shared action driver for printed multiplayer attacking-copy continuations.
use crate::common::{issued, pass, submit, wire_pack};
use crate::knight::object_in;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    AttackOrigin, DefenderRef, ObjectRole, PhaseKind, PlayerTopology, PriorityState,
    RegionPlacement, SeatId, StepKind, TopologyDescriptor, ZoneKind,
};
use vizier_magic_wire::{
    EditorTurnBoundary, EditorTurnHistory, EditorZone, MagicCommand, MagicEngine, MagicOutcome,
    PositionEdit, VisibleActionKind,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const C: PlayerId = PlayerId(3);
pub(crate) const D: PlayerId = PlayerId(4);
pub(crate) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(crate) const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
pub(crate) const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";

pub(crate) fn position(
    source: &str,
    seats: u32,
    battlefield: &[&str],
    hand: &[&str],
) -> MagicEngine {
    let pack = wire_pack(source);
    let mut topology = TopologyDescriptor::standard_two_player([A, B], 20_i64.into());
    topology.players.extend((2..seats).map(|i| PlayerTopology {
        seat: SeatId(i),
        player: PlayerId(i + 1),
        starting_life: 20_i64.into(),
    }));
    let decks = topology
        .players
        .iter()
        .map(|p| (p.player, vec![pack.id_for_oracle(BEAR).unwrap(); 4]))
        .collect();
    let game =
        MagicEngine::new_with_topology(MatchId([83; 16]), [83; 32], pack, &topology, decks, 0)
            .unwrap();
    let mut draft = game.begin_position_edit().unwrap();
    let mut edits = Vec::new();
    for (destination, cards) in [
        (EditorZone::Battlefield, battlefield),
        (EditorZone::Hand(A), hand),
    ] {
        edits.extend(cards.iter().map(|oracle| PositionEdit::Add {
            definition: game.card_pack().id_for_oracle(oracle).unwrap(),
            owner: A,
            destination,
            placement: RegionPlacement::Top,
        }));
    }
    edits.push(PositionEdit::Turn {
        player: A,
        boundary: EditorTurnBoundary::PrecombatMain,
        history: EditorTurnHistory::NewTurn,
    });
    draft.apply(0, &edits).unwrap();
    draft.fork(1, MatchId([84; 16])).unwrap()
}

pub(crate) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(crate) fn round(game: &mut MagicEngine, id: &mut u64) {
    for _ in game.players() {
        committed(&pass(game, id));
    }
}

pub(crate) fn attack(game: &mut MagicEngine, id: &mut u64, oracle: &str, defender: PlayerId) {
    round(game, id);
    round(game, id);
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let declaration = |attackers| MagicCommand::DeclareAttackers {
        attackers,
        defender,
        attacker_defenders: vec![],
        bands: vec![],
    };
    let before = game.state().canonical_hash();
    let bad = declaration(vec![object, object]);
    assert!(matches!(
        submit(game, id, A, bad),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    *id += 1;
    committed(&issued(game, id, A, &declaration(vec![object])));
}

pub(crate) fn tokens(game: &MagicEngine) -> Vec<ObjectId> {
    game.state()
        .active_objects()
        .filter(|(_, o)| o.is_token() && matches!(&o.role, ObjectRole::Permanent(_)))
        .map(|(id, _)| id)
        .collect()
}

pub(crate) fn verify_copies(
    game: &MagicEngine,
    expected: &[PlayerId],
    power: i64,
) -> Vec<(PlayerId, ObjectId)> {
    let context = game.state().active_flow_context().unwrap();
    let combat = context.flow().combat.as_ref().unwrap();
    let mut copies = Vec::new();
    for token in tokens(game) {
        let state = game.state().active_object(token).unwrap();
        assert!(
            matches!(&state.role, ObjectRole::Permanent(p) if p.tapped && p.base_controller == A)
        );
        let current = game.current_characteristics(token).unwrap();
        assert_eq!(current.power.unwrap().get(), power);
        assert!(current.type_line.supertypes.is_empty());
        let assignment = combat
            .attackers
            .iter()
            .find(|a| a.attacker == token)
            .unwrap();
        assert_eq!(assignment.origin, AttackOrigin::PutAttackingStated);
        let player = assignment.defending_player;
        assert_eq!(
            assignment.current_defender,
            Some(DefenderRef::Player(player))
        );
        copies.push((player, token));
    }
    copies.sort_unstable();
    assert_eq!(copies.iter().map(|(p, _)| *p).collect::<Vec<_>>(), expected);
    copies
}

pub(crate) fn unblocked(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..96 {
        if let Some(order) = game.pending_trigger_order_decision() {
            assert_eq!(order.player, A);
            let choice = order.choose(order.candidates.clone()).unwrap();
            *id = game.pending_command_id().unwrap().0;
            committed(&submit(game, id, A, choice));
            continue;
        }
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.phase == PhaseKind::PostcombatMain {
            return;
        }
        if matches!(flow.priority, PriorityState::Window { .. }) {
            committed(&pass(game, id));
        } else {
            assert_eq!(flow.turn.step, Some(StepKind::DeclareBlockers));
            let blocker = game
                .players()
                .into_iter()
                .find(|player| {
                    game.project_with(&mut vizier_magic_wire::ViewerProjection::for_player_view(
                        *player, 9,
                    ))
                    .actions
                    .iter()
                    .any(|offer| offer.kind == VisibleActionKind::DeclareBlockers)
                })
                .expect("next defender");
            let command = MagicCommand::DeclareBlockers { blocks: vec![] };
            committed(&issued(game, id, blocker, &command));
        }
    }
    panic!("did not reach postcombat main");
}

pub(crate) fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    game.state()
        .active_instance()
        .players
        .get(&player)
        .unwrap()
        .life
        .get()
}
