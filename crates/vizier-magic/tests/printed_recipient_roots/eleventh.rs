//! The Eleventh Hour enters through its printed cast in recipient roots.
#[path = "eleventh_search.rs"]
mod search;
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SAGA: &str = "6b3e1aaf-6909-400a-88f2-9e9fde9a0cf7";
const DOCTOR: &str = "5611b70d-f8d1-4a8f-b9a2-a356264a7c46";
const BEAR: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn funded() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("eleventh_sources.jsonl"));
    let mut rows = vec![
        (SAGA, A, ZoneKind::Hand),
        (DOCTOR, A, ZoneKind::Library),
        (DOCTOR, B, ZoneKind::Library),
        (BEAR, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 6));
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
        MatchId([234; 16]),
        [234; 32],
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
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, ISLAND, 4);
    (game, id)
}

fn saga_has_first_lore(game: &MagicEngine) {
    let saga = object_in(game, None, ZoneKind::Battlefield, SAGA);
    let flow = game.state().active_flow_context().unwrap();
    let row = flow.objects().find(|(id, _)| *id == saga).unwrap().1;
    assert_eq!(row.counters.values().map(|n| n.get()).sum::<i64>(), 1);
    assert_eq!(
        flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
            .unwrap()
            .len(),
        1,
        "chapter I waits on the stack"
    );
}

fn pass_issued(game: &mut MagicEngine, id: &mut u64) {
    let PriorityState::Window { holder, .. } =
        game.state().active_flow_context().unwrap().flow().priority
    else {
        panic!("priority window")
    };
    let command = MagicCommand::PassPriority;
    let mut projection = ViewerProjection::for_player_view(holder, 7);
    let action = game
        .player_view_action_for_command(&mut projection, holder, &command)
        .unwrap();
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let fence = game.player_view_fence();
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(100 + u64::from(holder.0)),
            ClientCommandId(*id),
        )
        .unwrap();
    assert_eq!(bound, command);
    assert!(matches!(
        game.submit(meta, bound),
        MagicOutcome::Committed(_)
    ));
    *id += 1;
}

#[test]
fn printed_eleventh_cast_enters_from_independent_recipient_roots() {
    let (mut native, mut native_id) = funded();
    for viewer in [A, B] {
        view_roundtrip_and_root(&native, viewer, "The Eleventh Hour", "funded cast");
        let graph = native.semantic_reference_graph(viewer).unwrap();
        assert!(
            graph.visible_other_hands.is_empty(),
            "opponent hand is private"
        );
    }
    let mut actor_root = root(&native, A).expect("caster's decoded root");
    let saga = object_in(&actor_root, Some(A), ZoneKind::Hand, SAGA);
    let command = MagicCommand::CastSpell { object: saga };
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let issued = actor_root
        .player_view_action_for_command(&mut projection, A, &command)
        .unwrap();
    let issued = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&issued),
    )
    .unwrap();
    let fence = actor_root.player_view_fence();
    let before = actor_root.state().clone();
    assert!(
        actor_root
            .player_view_dispatch_at(
                &fence,
                &mut ViewerProjection::for_player_view(B, 7),
                &issued,
                ActorId(102),
                ClientCommandId(9000),
            )
            .is_err()
    );
    assert_eq!(actor_root.state(), &before);
    let (meta, bound) = actor_root
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &issued,
            ActorId(101),
            ClientCommandId(9000),
        )
        .unwrap();
    assert_eq!(bound, command);
    let outcome = actor_root.submit(meta, bound);
    let mut actor_id = 9000;
    finish_payment(&mut actor_root, &mut actor_id, outcome);
    actor_id = 9001;
    let after = actor_root.state().clone();
    assert!(
        actor_root
            .player_view_dispatch_at(
                &fence,
                &mut projection,
                &issued,
                ActorId(101),
                ClientCommandId(9001)
            )
            .is_err()
    );
    assert_eq!(
        actor_root.state(),
        &after,
        "stale cast must not mutate state"
    );

    let saga = object_in(&native, Some(A), ZoneKind::Hand, SAGA);
    let outcome = submit(
        &mut native,
        &mut native_id,
        A,
        MagicCommand::CastSpell { object: saga },
    );
    finish_payment(&mut native, &mut native_id, outcome);
    for viewer in [A, B] {
        view_roundtrip_and_root(&native, viewer, "The Eleventh Hour", "Saga spell on stack");
    }
    let mut observer_root = root(&native, B).expect("opponent's decoded stack root");
    let mut observer_id = 10000;
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut native, &mut native_id),
            MagicOutcome::Committed(_)
        ));
        pass_issued(&mut actor_root, &mut actor_id);
        pass_issued(&mut observer_root, &mut observer_id);
    }
    for game in [&native, &actor_root, &observer_root] {
        saga_has_first_lore(game);
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, "The Eleventh Hour", "chapter I on stack");
        }
    }
}
