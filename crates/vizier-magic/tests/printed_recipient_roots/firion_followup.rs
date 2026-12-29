use super::*;

pub(super) fn token_count(game: &MagicEngine) -> usize {
    game.state()
        .active_objects()
        .filter(|(_, object)| object.is_token())
        .count()
}

pub(super) fn continue_to_next_upkeep(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.player.active() == Some(B) && token_count(game) == 0 {
            return;
        }
        let command = match flow.flow().priority {
            PriorityState::Window { .. } => {
                assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
                continue;
            }
            PriorityState::Unavailable => match flow.flow().turn.step {
                Some(StepKind::DeclareAttackers) => MagicCommand::DeclareAttackers {
                    attackers: vec![],
                    defender: B,
                    bands: vec![],
                    attacker_defenders: vec![],
                },
                Some(StepKind::DeclareBlockers) => MagicCommand::DeclareBlockers { blocks: vec![] },
                step => panic!("unexpected step {step:?}"),
            },
            PriorityState::TriggerPlacement { .. } => {
                let pending = game.pending_trigger_order_decision().unwrap();
                let choice = pending.choose(pending.candidates.clone()).unwrap();
                let player = pending.player;
                assert!(matches!(
                    submit(game, id, player, choice),
                    MagicOutcome::Committed(_)
                ));
                continue;
            }
        };
        let player = if matches!(command, MagicCommand::DeclareBlockers { .. }) {
            B
        } else {
            A
        };
        assert!(matches!(
            submit(game, id, player, command),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("next upkeep did not sacrifice the created copies")
}

fn cast_sword(game: &mut MagicEngine, id: &mut u64) {
    let sword = object_in(game, Some(A), ZoneKind::Hand, SWORD);
    let result = submit(game, id, A, MagicCommand::CastSpell { object: sword });
    finish_payment(game, id, result);
    resolve(game, id);
    resolve(game, id);
}

fn encoded_view(engine: &MagicEngine, viewer: PlayerId) -> Vec<u8> {
    use vizier_core::Hash256;
    use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use vizier_magic_wire::{SemanticLocation, SemanticRegionHandle};
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    assert_eq!(
        vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap(),
        view
    );
    bytes
}

#[test]
fn printed_firion_opponent_hidden_hand_twin() {
    let (mut first, mut first_id) = fixture(MOUNTAIN, false);
    let (mut second, mut second_id) = fixture(BEAR, false);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
    cast_sword(&mut first, &mut first_id);
    cast_sword(&mut second, &mut second_id);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
    continue_to_next_upkeep(&mut first, &mut first_id);
    continue_to_next_upkeep(&mut second, &mut second_id);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
}

#[test]
fn printed_firion_doubled_copies_independent_upkeep_roots() {
    let (mut native, mut id) = fixture(MOUNTAIN, true);
    cast_sword(&mut native, &mut id);
    assert_eq!(
        token_count(&native),
        2,
        "token entries must not recursively trigger Firion"
    );
    let mut control = native.clone();
    let mut control_id = 3000;
    continue_to_next_upkeep(&mut control, &mut control_id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&native, viewer, "Firion", "two replacement-created copies");
        let mut branch = root(&native, viewer).expect("recipient root with two copies");
        assert_eq!(token_count(&branch), 2);
        let mut branch_id = 4000 + u64::from(viewer.0);
        continue_to_next_upkeep(&mut branch, &mut branch_id);
        assert_eq!(token_count(&branch), token_count(&control));
        let original = object_in(&branch, None, ZoneKind::Battlefield, SWORD);
        assert_eq!(
            branch.current_characteristics(original).unwrap().controller,
            Some(A)
        );
        view_roundtrip_and_root(&branch, viewer, "Firion", "both copies sacrificed");
    }
}
