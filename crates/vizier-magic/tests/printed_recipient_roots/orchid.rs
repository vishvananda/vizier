//! Printed White Orchid Phantom: target authority and private search continuation.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PHANTOM: &str = "6edd2a36-3d65-4bf9-bd82-b6d03a7e8fea";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const TROPICAL: &str = "74b7fe23-5d3a-4092-8d78-7c0eba8f6f73";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture(secret: &str) -> (MagicEngine, u64) {
    fixture_with_basic(secret, FOREST)
}

fn fixture_with_basic(secret: &str, basic: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("orchid-sources.jsonl"));
    let rows = [
        (PHANTOM, A, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (TROPICAL, B, ZoneKind::Battlefield),
        (PLAINS, B, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Hand),
        (secret, B, ZoneKind::Hand),
        (basic, B, ZoneKind::Library),
        (TROPICAL, B, ZoneKind::Library),
        (BEAR, B, ZoneKind::Library),
        (FOREST, A, ZoneKind::Library),
        (PLAINS, A, ZoneKind::Library),
    ];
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
    let mut engine = MagicEngine::new_puzzle(
        MatchId([173; 16]),
        [173; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut engine, &mut id, A, PLAINS, 2);
    let object = object_in(&engine, Some(A), ZoneKind::Hand, PHANTOM);
    let outcome = submit(&mut engine, &mut id, A, MagicCommand::CastSpell { object });
    finish_payment(&mut engine, &mut id, outcome);
    (engine, id)
}

fn paired(engine: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(engine, viewer, "white-orchid-phantom", stage);
    }
}

fn until_target(engine: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if engine.pending_target_decision().is_some() {
            return;
        }
        let outcome = pass(engine, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("entry target not offered");
}

/// Dispatch the actual recipient-issued decision, including its wire round trip.
fn dispatch_choice(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let action = engine
        .player_view_action_for_command(&mut projection, player, command)
        .expect("decision authority's issued action");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&bytes).expect("decision action wire");
    assert_eq!(decoded, action);
    let other = if player == A { B } else { A };
    assert!(
        engine
            .player_view_dispatch(
                &mut ViewerProjection::for_player_view(other, 7),
                &decoded,
                ActorId(100 + u64::from(other.0)),
                ClientCommandId(*id)
            )
            .is_err(),
        "another player cannot dispatch this decision"
    );
    let (meta, bound) = engine
        .player_view_dispatch(
            &mut projection,
            &decoded,
            ActorId(100 + u64::from(player.0)),
            ClientCommandId(*id),
        )
        .expect("issued decision dispatch");
    assert_eq!(&bound, command);
    let outcome = engine.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
        assert!(
            engine
                .player_view_dispatch(
                    &mut projection,
                    &decoded,
                    ActorId(100 + u64::from(player.0)),
                    ClientCommandId(*id)
                )
                .is_err(),
            "consumed decision capability is stale"
        );
    }
    outcome
}

fn target_land(engine: &mut MagicEngine) {
    let land = object_in(engine, None, ZoneKind::Battlefield, TROPICAL);
    let basic = object_in(engine, None, ZoneKind::Battlefield, PLAINS);
    let choice = engine.pending_target_decision().unwrap();
    assert_eq!(choice.player, A);
    let group = &choice.groups[0];
    assert!(group.legal_targets.contains(&Target::Object(land)));
    assert!(!group.legal_targets.contains(&Target::Object(basic)));
    let command = choice.choose_single(Target::Object(land)).unwrap();
    let mut id = engine.pending_command_id().unwrap().0;
    let result = dispatch_choice(engine, &mut id, A, &command);
    finish_payment(engine, &mut id, result);
}

fn until_search_offer(engine: &mut MagicEngine) {
    let mut id = 300;
    for _ in 0..8 {
        if engine.pending_value_decision().is_some() {
            return;
        }
        let result = pass(engine, &mut id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{result:?}"
        );
    }
    panic!("land controller's optional search missing");
}

fn answer_search(engine: &mut MagicEngine, accept: bool) {
    let choice = engine.pending_value_decision().expect("search offer");
    assert_eq!(choice.authority, B);
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::Bool(accept),
    };
    assert!(
        engine
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(B, 7),
                B,
                &command
            )
            .is_ok()
    );
    assert!(
        engine
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command
            )
            .is_err()
    );
    let mut id = engine.pending_command_id().unwrap().0;
    let result = dispatch_choice(engine, &mut id, B, &command);
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "{result:?}"
    );
}

fn choose_forest(engine: &mut MagicEngine) {
    let forest = object_in(engine, Some(B), ZoneKind::Library, FOREST);
    let dual = object_in(engine, Some(B), ZoneKind::Library, TROPICAL);
    let command = if let Some(choice) = engine.pending_object_choice_decision() {
        assert_eq!(choice.player, B);
        assert!(choice.candidates.contains(&forest));
        assert!(!choice.candidates.contains(&dual));
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: forest,
        }
    } else {
        let choice = engine
            .pending_object_group_decision()
            .expect("private basic-land search");
        assert_eq!(choice.player, B);
        assert!(choice.candidates.contains(&forest));
        assert!(!choice.candidates.contains(&dual));
        choice.choose(vec![forest]).unwrap()
    };
    assert!(
        engine
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(B, 7),
                B,
                &command
            )
            .is_ok()
    );
    assert!(
        engine
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command
            )
            .is_err()
    );
    let mut id = engine.pending_command_id().unwrap().0;
    let outcome = dispatch_choice(engine, &mut id, B, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[test]
fn printed_orchid_opponent_search_and_decline_rebuild_both_views() {
    let (mut engine, mut id) = fixture(MOUNTAIN);
    paired(&engine, "spell on stack");
    until_target(&mut engine, &mut id);
    paired(&engine, "entry target");
    let mut chooser = root(&engine, A).expect("target chooser root");
    target_land(&mut chooser);
    until_search_offer(&mut chooser);
    object_in(&chooser, Some(B), ZoneKind::Graveyard, TROPICAL);
    paired(&chooser, "opponent's search offer");
    for accept in [false, true] {
        let mut branch = root(&chooser, B).expect("search controller root");
        answer_search(&mut branch, accept);
        if accept {
            paired(&branch, "private search selection");
            let mut selected = root(&branch, B).expect("searcher's independent root");
            choose_forest(&mut selected);
            let forest = object_in(&selected, None, ZoneKind::Battlefield, FOREST);
            let flow = selected.state().active_flow_context().unwrap();
            let row = flow.objects().find(|(id, _)| *id == forest).unwrap().1;
            assert!(matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.tapped));
            assert_eq!(region(&selected, B, ZoneKind::Hand).len(), 1);
            paired(&selected, "search completed");
        } else {
            object_in(&branch, Some(B), ZoneKind::Library, FOREST);
            assert_eq!(region(&branch, B, ZoneKind::Hand).len(), 1);
            paired(&branch, "search declined");
        }
    }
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
fn printed_orchid_opponent_hidden_hand_privacy_twin() {
    let (mut first, mut first_id) = fixture(MOUNTAIN);
    let (mut second, mut second_id) = fixture(BEAR);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
    until_target(&mut first, &mut first_id);
    until_target(&mut second, &mut second_id);
    target_land(&mut first);
    target_land(&mut second);
    until_search_offer(&mut first);
    until_search_offer(&mut second);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
    answer_search(&mut first, true);
    answer_search(&mut second, true);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
}

#[test]
fn printed_orchid_no_target_keeps_land_and_library_across_roots() {
    use vizier_magic_wire::TargetSelection;
    let (mut engine, mut id) = fixture(MOUNTAIN);
    until_target(&mut engine, &mut id);
    let mut root = root(&engine, A).expect("chooser root");
    let decision = root.pending_target_decision().expect("optional target");
    let group = decision.groups[0].id;
    let command = MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: vec![TargetSelection {
            group_id: group,
            targets: Vec::new(),
            divisions: Vec::new(),
        }],
    };
    let mut id = root.pending_command_id().unwrap().0;
    let result = dispatch_choice(&mut root, &mut id, A, &command);
    finish_payment(&mut root, &mut id, result);
    crate::knight::resolve(&mut root, &mut id);
    object_in(&root, None, ZoneKind::Battlefield, TROPICAL);
    object_in(&root, Some(B), ZoneKind::Library, FOREST);
    assert!(root.pending_value_decision().is_none());
    paired(&root, "no target completed");
}

#[test]
fn printed_orchid_private_library_twin_keeps_search_hidden() {
    let (mut first, mut first_id) = fixture_with_basic(MOUNTAIN, FOREST);
    let (mut second, mut second_id) = fixture_with_basic(MOUNTAIN, PLAINS);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
    until_target(&mut first, &mut first_id);
    until_target(&mut second, &mut second_id);
    target_land(&mut first);
    target_land(&mut second);
    until_search_offer(&mut first);
    until_search_offer(&mut second);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
    answer_search(&mut first, true);
    answer_search(&mut second, true);
    assert_eq!(encoded_view(&first, A), encoded_view(&second, A));
}
