//! Printed Revelation: serialized private scry and public reveal continuation.
#[path = "revelation_short.rs"]
mod short;
use crate::common::{pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{CardObservation, MagicEventKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "ba9cd7bc-846f-4b5c-a1dc-9763a60dafc9";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("revelation-source.jsonl"));
    let mut rows = vec![(SPELL, A, ZoneKind::Hand), (CAT, B, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 7));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 5));
    rows.push((CAT, A, ZoneKind::Library));
    rows.push((FOREST, A, ZoneKind::Library));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 6));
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
        MatchId([167; 16]),
        [167; 32],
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
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn pending_scry(mut game: MagicEngine, id: &mut u64) -> MagicEngine {
    short::issued_cast(&mut game, id);
    assert!(matches!(pass(&mut game, id), MagicOutcome::Committed(_)));
    let result = pass(&mut game, id);
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "scry: {result:?}"
    );
    assert!(game.pending_object_group_decision().is_some());
    game
}

fn choose(game: &mut MagicEngine, objects: Vec<vizier_core::ObjectId>) {
    let decision = game.pending_object_group_decision().expect("scry decision");
    assert_eq!(decision.authority, A);
    let command = decision.choose(objects).expect("offered scry choice");
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command
        )
        .is_err()
    );
    let fence = game.player_view_fence();
    let before = game.state().clone();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let issued = game
        .player_view_action_for_command(&mut projection, A, &command)
        .expect("issued choice");
    let decoded = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&issued),
    )
    .unwrap();
    let id = game.pending_command_id().unwrap();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(B, 7),
            &decoded,
            ActorId(102),
            id
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    let (meta, bound) = game
        .player_view_dispatch_at(&fence, &mut projection, &decoded, ActorId(101), id)
        .expect("bind choice");
    assert_eq!(bound, command);
    let result = game.submit(meta, bound);
    let after = game.state().clone();
    assert!(
        game.player_view_dispatch_at(&fence, &mut projection, &decoded, ActorId(101), id)
            .is_err()
    );
    assert_eq!(game.state(), &after);
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "choice: {result:?}"
    );
}

fn assert_public_reveal(game: &MagicEngine, first_batch: usize, object: vizier_core::ObjectId) {
    let mut observer = Vec::new();
    let mut announced = Vec::new();
    for event in game
        .batches()
        .iter()
        .skip(first_batch)
        .flat_map(|batch| &batch.events)
    {
        if let MagicEventKind::ObjectKnowledgeGranted {
            viewer,
            grants,
            observation,
            ..
        } = &event.kind
        {
            if *viewer == B {
                observer.extend(grants.iter().map(|grant| grant.object));
            }
            if *viewer == A && *observation == Some(CardObservation::Revealed) {
                announced.extend(grants.iter().map(|grant| grant.object));
            }
        }
    }
    assert_eq!(
        observer,
        vec![object],
        "only the revealed card is shown to the other player"
    );
    assert_eq!(
        announced,
        vec![object],
        "the instruction actually reveals the selected card"
    );
}

#[test]
fn printed_revelation_serialized_scry_and_reveal_controls() {
    for viewer in [A, B] {
        for mode in 0..3 {
            let creature = mode != 1;
            let initial = fixture();
            let mut id = 1000;
            let branch = root(&initial, viewer).expect("initial independent recipient root");
            let game = pending_scry(branch, &mut id);
            for player in [A, B] {
                view_roundtrip_and_root(&game, player, "Revelation", "private scry");
            }
            assert!(
                root_with_graph(&game, B, |graph| {
                    assert!(graph.visible_library.is_empty(), "scry is private");
                    assert!(graph.visible_other_hands.is_empty());
                })
                .is_err(),
                "opponent has no private scry authority"
            );
            let mut chooser = root(&game, A).expect("scry authority root");
            let before = region(&chooser, A, ZoneKind::Hand).len();
            let group = chooser.pending_object_group_decision().unwrap();
            let cat = object_in(&chooser, Some(A), ZoneKind::Library, CAT);
            assert!(group.candidates.contains(&cat));
            for (revision, objects) in [
                (group.expected_revision, vec![cat, cat]),
                (
                    vizier_core::StateRevision(group.expected_revision.0.saturating_sub(1)),
                    vec![cat],
                ),
            ] {
                let mut rejected = chooser.clone();
                let before = rejected.state().clone();
                let mut command_id = rejected.pending_command_id().unwrap().0;
                let outcome = submit(
                    &mut rejected,
                    &mut command_id,
                    A,
                    MagicCommand::ChooseObjectGroup {
                        decision_id: group.id,
                        decision_revision: revision,
                        objects,
                    },
                );
                assert!(
                    matches!(outcome, MagicOutcome::Rejected(_)),
                    "forged or stale scry: {outcome:?}"
                );
                assert_eq!(rejected.state(), &before);
            }
            let keep = if creature {
                cat
            } else {
                *group
                    .candidates
                    .iter()
                    .find(|object| **object != cat)
                    .unwrap()
            };
            let (first_batch, revealed, expected_top) = if mode == 2 {
                choose(&mut chooser, vec![]);
                for player in [A, B] {
                    view_roundtrip_and_root(&chooser, player, "Revelation", "top order");
                }
                chooser = root(&chooser, A).expect("independent top-order root");
                let cat = object_in(&chooser, Some(A), ZoneKind::Library, CAT);
                let next = chooser.pending_object_group_decision().expect("top order");
                let mut order = next.candidates.clone();
                let position = order.iter().position(|object| *object == cat).unwrap();
                order.swap(0, position);
                let expected_top = order[1..].to_vec();
                let first_batch = chooser.batches().len();
                choose(&mut chooser, order);
                (first_batch, cat, Some(expected_top))
            } else {
                let bottom = group
                    .candidates
                    .iter()
                    .copied()
                    .filter(|object| *object != keep)
                    .collect();
                let first_batch = chooser.batches().len();
                choose(&mut chooser, bottom);
                (first_batch, keep, None)
            };
            if let Some(expected_top) = expected_top {
                let library = region(&chooser, A, ZoneKind::Library);
                let actual_top = library
                    .iter()
                    .rev()
                    .copied()
                    .take(expected_top.len())
                    .collect::<Vec<_>>();
                assert_eq!(
                    actual_top, expected_top,
                    "remaining scry order after drawing the revealed card"
                );
            }
            assert_public_reveal(&chooser, first_batch, revealed);
            assert!(chooser.pending_object_group_decision().is_none());
            assert_eq!(
                chooser.state().root_instance().players[&A].life.get(),
                if creature { 22 } else { 20 }
            );
            assert_eq!(
                region(&chooser, A, ZoneKind::Hand).len(),
                before + usize::from(creature)
            );
            if creature {
                object_in(&chooser, Some(A), ZoneKind::Hand, CAT);
            }
            for player in [A, B] {
                view_roundtrip_and_root(&chooser, player, "Revelation", "resolved");
                root_with_graph(&chooser, player, |graph| {
                    assert!(
                        graph.visible_other_hands.is_empty(),
                        "unrelated hand stays private"
                    );
                })
                .expect("resolved recipient root");
            }
        }
    }
}
