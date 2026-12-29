//! Three-player printed Collector, created through ordinary game actions.
#[path = "ruby_multi_root.rs"]
mod root;
use super::helpers::{A, B, HOST, PLAINS, RUBY, issued};
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{object_in, tap_mana};
use root::{ruby_in_hand, three_player_root};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    CardLikeRepresentation, DefenderRef, ObjectRole, PhaseKind, PlayerTopology, PriorityState,
    SeatId, StepKind, TopologyDescriptor, ZoneKind,
};
use vizier_magic_wire::{
    AttackerDefender, MagicCommand, MagicEngine, MagicOutcome, ViewerProjection,
};

const C: PlayerId = PlayerId(3);
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("ruby-sources.jsonl"));
    let mut topology = TopologyDescriptor::standard_two_player([A, B], 20.into());
    topology.players = [A, B, C]
        .into_iter()
        .enumerate()
        .map(|(index, player)| PlayerTopology {
            seat: SeatId(u32::try_from(index).unwrap()),
            player,
            starting_life: 20.into(),
        })
        .collect();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let mut deck_a = vec![forest; 8];
    deck_a.extend(
        [PLAINS, HOST, ORNITHOPTER, ORNITHOPTER, ORNITHOPTER]
            .map(|id| pack.id_for_oracle(id).unwrap()),
    );
    let decks = vec![(A, deck_a), (B, vec![forest; 13]), (C, vec![forest; 13])];
    MagicEngine::new_with_topology(MatchId([198; 16]), [198; 32], pack, &topology, decks, 5)
        .unwrap()
}

fn advance_empty(game: &mut MagicEngine, id: &mut u64, stop: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..240 {
        if stop(game) {
            return;
        }
        let flow = game.state().active_flow_context().unwrap();
        let active = flow.flow().turn.player.active().unwrap();
        let outcome = match flow.flow().priority {
            PriorityState::Window { .. } => pass(game, id),
            PriorityState::Unavailable => match flow.flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    game,
                    id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: vec![],
                        defender: if active == A { B } else { A },
                        bands: vec![],
                        attacker_defenders: vec![],
                    },
                ),
                other => panic!("unexpected multiplayer phase: {other:?}"),
            },
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger ordering"),
        };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance: {outcome:?}"
        );
    }
    panic!("multiplayer boundary not reached")
}

fn cast_and_resolve(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let outcome = issued(game, id, &MagicCommand::CastSpell { object });
    finish_payment(game, id, outcome);
    for _ in 0..3 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
}

fn before_split_attack() -> MagicEngine {
    let mut game = fixture();
    let mut id = 1;
    advance_empty(&mut game, &mut id, |g| {
        let flow = g.state().active_flow_context().unwrap();
        flow.flow().turn.player.active() == Some(A)
            && flow.flow().turn.phase == PhaseKind::PrecombatMain
            && flow.flow().turn.step.is_none()
    });
    let plains = object_in(&game, Some(A), ZoneKind::Hand, PLAINS);
    assert!(matches!(
        issued(
            &mut game,
            &mut id,
            &MagicCommand::PlayLand { object: plains }
        ),
        MagicOutcome::Committed(_)
    ));
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    cast_and_resolve(&mut game, &mut id, HOST);
    for _ in 0..3 {
        cast_and_resolve(&mut game, &mut id, ORNITHOPTER);
    }
    for player in [B, C] {
        advance_empty(&mut game, &mut id, |g| {
            let flow = g.state().active_flow_context().unwrap();
            flow.flow().turn.player.active() == Some(player)
                && flow.flow().turn.phase == PhaseKind::PrecombatMain
        });
    }
    advance_empty(&mut game, &mut id, |g| {
        let flow = g.state().active_flow_context().unwrap();
        flow.flow().turn.player.active() == Some(A)
            && flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
    });
    game
}

fn attackers(game: &MagicEngine) -> Vec<ObjectId> {
    let definition = game.card_pack().id_for_oracle(ORNITHOPTER).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap().iter().copied()
        .filter(|object| flow.objects().any(|(id, state)| id == *object
            && state.representation.card_like().and_then(CardLikeRepresentation::card_definition) == Some(definition)
            && matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.base_controller == A)))
        .collect()
}

fn split_attack(game: &mut MagicEngine, id: &mut u64) {
    let attackers = attackers(game);
    assert_eq!(attackers.len(), 3);
    let command = MagicCommand::DeclareAttackers {
        attackers: attackers.clone(),
        defender: B,
        bands: vec![],
        attacker_defenders: vec![
            AttackerDefender {
                attacker: attackers[1],
                defender: DefenderRef::Player(C),
            },
            AttackerDefender {
                attacker: attackers[2],
                defender: DefenderRef::Player(C),
            },
        ],
    };
    let fence = game.player_view_fence();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, &command)
        .unwrap();
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let before = game.state().clone();
    for wrong in [B, C] {
        assert!(
            game.player_view_dispatch_at(
                &fence,
                &mut ViewerProjection::for_player_view(wrong, 7),
                &action,
                ActorId(100 + u64::from(wrong.0)),
                ClientCommandId(*id)
            )
            .is_err()
        );
        assert_eq!(game.state(), &before);
    }
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(*id),
        )
        .unwrap();
    assert_eq!(bound, command);
    assert!(matches!(
        game.submit(meta, bound),
        MagicOutcome::Committed(_)
    ));
    let after = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(*id)
        )
        .is_err()
    );
    assert_eq!(game.state(), &after);
    *id += 1;
    for _ in 0..3 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
}

#[test]
fn printed_ruby_split_attack_continues_from_all_three_serialized_roots() {
    let native = before_split_attack();
    let mut native_control = native.clone();
    split_attack(&mut native_control, &mut 31000);
    assert_eq!(ruby_in_hand(&native_control), 1);
    for viewer in [A, B, C] {
        let mut game = three_player_root(&native, viewer);
        let mut id = 32000 + u64::from(viewer.0) * 100;
        split_attack(&mut game, &mut id);
        assert_eq!(ruby_in_hand(&game), ruby_in_hand(&native_control));
        for observer in [A, B, C] {
            let restored = three_player_root(&game, observer);
            assert_eq!(ruby_in_hand(&restored), 1);
        }
    }
}
