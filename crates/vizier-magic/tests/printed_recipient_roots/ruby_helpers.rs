//! Ruby Collector's actual attack trigger and its conjured printed mana source.
use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const HOST: &str = "ca927d6b-77f7-49fa-a686-12fa981a8bd4";
pub(super) const RUBY: &str = "ed85fa82-e4fa-434b-92a8-36b6075708d1";
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
pub(super) const BLINK: &str = "6879f5ce-7a1b-4606-bad1-885779b0d456";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

pub(super) fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("ruby-sources.jsonl"));
    let mut rows = vec![
        (HOST, A, ZoneKind::Battlefield),
        (BLINK, A, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (FOREST, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((BEAR, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((BEAR, B, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 6));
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
    MagicEngine::new_puzzle(
        MatchId([191; 16]),
        [191; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(super) fn paired(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "ruby collector", stage);
    }
}

pub(super) fn advance(game: &mut MagicEngine, id: &mut u64, stop: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..100 {
        if stop(game) {
            return;
        }
        let flow = game.state().active_flow_context().unwrap();
        let active = flow.flow().turn.player.active().unwrap();
        let defender = if active == A { B } else { A };
        let outcome = match flow.flow().priority {
            PriorityState::Window { .. } => pass(game, id),
            PriorityState::Unavailable => match flow.flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    game,
                    id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: vec![],
                        defender,
                        bands: vec![],
                        attacker_defenders: vec![],
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    game,
                    id,
                    defender,
                    MagicCommand::DeclareBlockers { blocks: vec![] },
                ),
                other => panic!("unexpected declaration step: {other:?}"),
            },
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger ordering"),
        };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance: {outcome:?}"
        );
    }
    panic!("requested boundary not reached")
}

pub(super) fn issued(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    issued_as(game, id, A, command)
}

pub(super) fn issued_as(
    game: &mut MagicEngine,
    id: &mut u64,
    actor: PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let other = if actor == A { B } else { A };
    let fence = game.player_view_fence();
    let mut projection = ViewerProjection::for_player_view(actor, 7);
    let action = game
        .player_view_action_for_command(&mut projection, actor, command)
        .expect("issued action");
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let before = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(other, 7),
            &action,
            ActorId(100 + u64::from(other.0)),
            ClientCommandId(*id)
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(100 + u64::from(actor.0)),
            ClientCommandId(*id),
        )
        .expect("bind");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        let after = game.state().clone();
        assert!(
            game.player_view_dispatch_at(
                &fence,
                &mut projection,
                &action,
                ActorId(100 + u64::from(actor.0)),
                ClientCommandId(*id)
            )
            .is_err(),
            "stale issued fence"
        );
        assert_eq!(game.state(), &after);
        *id += 1;
    }
    outcome
}

pub(super) fn attackers(game: &MagicEngine) -> Vec<ObjectId> {
    let definition = game.card_pack().id_for_oracle(BEAR).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap().iter().copied().filter(|object| {
        flow.objects().any(|(id, state)| id == *object
            && state.representation.card_like().and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition) == Some(definition)
            && matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.base_controller == A))
    }).collect()
}

pub(super) fn power(game: &MagicEngine, object: ObjectId) -> i64 {
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}
