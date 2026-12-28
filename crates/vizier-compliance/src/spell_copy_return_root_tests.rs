//! A returned spell copy does not become a hand card during Learn.
use vizier_core::{Hash256, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::DecisionValue;
use vizier_magic::{
    HypotheticalPosition, SemanticLocation, SemanticRegionHandle, SimulationActionKind,
    SimulationTransition, ViewerProjection,
};

#[test]
fn returned_spell_copy_learn_and_priority_continue_from_recipient_root() {
    exercise_roots(false);
}

#[test]
fn returned_spell_copy_roots_keep_real_hand_card_private() {
    exercise_roots(true);
}

fn exercise_roots(with_private_card: bool) {
    let source = include_str!(
        "../../../compliance/cases/foundation/w53_divide_copy/12-divide-by-zero-returns-a-copy-of-a-spell.mtg"
    );
    let oracle: vizier_content_magic::CardSource =
        serde_json::from_str(include_str!("testdata/spell-copy-return.jsonl")).unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &["Forest", "Shock", "Twincast", "Divide by Zero"],
        &[oracle],
    )
    .unwrap();
    let source = if with_private_card {
        source.replace(
        "  card oracle \"7b1c1a0c-f443-4eb5-a430-9eea886361ca\" as $divide",
        "  card oracle \"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6\" as $private { owner = A; zone = hand; }\n  card oracle \"7b1c1a0c-f443-4eb5-a430-9eea886361ca\" as $divide",
    )
    } else {
        source.to_owned()
    };
    let parsed = crate::parse_input(&source, "returned spell copy").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(input.actions.len() - 5);
    let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
    let engine = crate::execute_fixture(fixture, &input)
        .unwrap()
        .fixture
        .engine;
    let parsed_after = crate::parse_input(&source, "returned spell copy after Learn").unwrap();
    let mut input_after = crate::elaborate_input(parsed_after, &pack).unwrap();
    input_after.actions.truncate(input_after.actions.len() - 3);
    let fixture_after = crate::build_fixture(&input_after, pack).unwrap();
    let engine_after = crate::execute_fixture(fixture_after, &input_after)
        .unwrap()
        .fixture
        .engine;
    let viewers: &[PlayerId] = if with_private_card {
        &[PlayerId(1), PlayerId(2), PlayerId(3)]
    } else {
        &[PlayerId(1)]
    };
    for &viewer in viewers {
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
        let mut projection = ViewerProjection::for_player_view(viewer, 1);
        let view = engine
            .player_view(&mut projection, cursor, |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap();
        let encoded = vizier_magic_wire::encode_player_view(&view).unwrap();
        let decoded = vizier_magic_wire::decode_player_view(&encoded, engine.card_pack()).unwrap();
        assert_eq!(view, decoded);
        let owner = decoded
            .view()
            .players
            .iter()
            .find(|player| player.id == PlayerId(1))
            .unwrap();
        let hand_size = usize::from(with_private_card);
        assert_eq!(
            owner.hand_size as usize, hand_size,
            "the spell copy is not a hand card"
        );
        if viewer == PlayerId(1) {
            assert_eq!(owner.hand.len(), hand_size);
            assert_eq!(decoded.recipient().graph().recipient_hand.len(), hand_size);
        } else {
            assert!(owner.hand.is_empty(), "the opponent's card stays private");
            assert!(decoded.recipient().graph().recipient_hand.is_empty());
        }
        let hypothesis =
            crate::recipient_root_case_audit::known_hypothesis(&engine, &decoded, &projection)
                .unwrap();
        let pending_root = HypotheticalPosition::from_recipient_graph(
            engine.card_pack().clone(),
            decoded.recipient().graph(),
            &hypothesis,
            [0x85; 32],
        );
        let mut root = if viewer == PlayerId(1) {
            pending_root.expect("the chooser can resume Learn")
        } else {
            assert!(
                matches!(
                    pending_root,
                    Err(vizier_magic::SimulationError::IncompleteKnowledge)
                ),
                "a private pending decision cannot be reconstructed by another recipient"
            );
            let mut after_projection = ViewerProjection::for_player_view(viewer, 1);
            let after_cursor = ObservationCursor::new(
                StreamScope {
                    session: engine_after.match_id().0,
                    recipient: viewer,
                    rules: engine_after.card_pack().ruleset().hash(),
                    content: engine_after.card_pack().canonical_hash(),
                    schema: CURSOR_SCHEMA,
                },
                Position {
                    sequence: 0,
                    digest: Hash256::ZERO,
                },
            )
            .unwrap();
            let after_view = engine_after
                .player_view(&mut after_projection, after_cursor, |player, kind| {
                    Some(SemanticLocation {
                        region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                        container: None,
                    })
                })
                .unwrap();
            let after_encoded = vizier_magic_wire::encode_player_view(&after_view).unwrap();
            let after_decoded =
                vizier_magic_wire::decode_player_view(&after_encoded, engine_after.card_pack())
                    .unwrap();
            assert_eq!(after_view, after_decoded);
            let after_hypothesis = crate::recipient_root_case_audit::known_hypothesis(
                &engine_after,
                &after_decoded,
                &after_projection,
            )
            .unwrap();
            HypotheticalPosition::from_recipient_graph(
                engine_after.card_pack().clone(),
                after_decoded.recipient().graph(),
                &after_hypothesis,
                [0x85; 32],
            )
            .unwrap()
        };
        for _ in 0..if viewer == PlayerId(1) { 2 } else { 0 } {
            let actions = root.legal_actions(1024).unwrap();
            let answer = actions
                .actions
                .iter()
                .find(|action| {
                    matches!(
                        action.kind,
                        SimulationActionKind::ChooseBoolean(false)
                            | SimulationActionKind::ChooseScalar(DecisionValue::Bool(false))
                    )
                })
                .expect("decline Learn choice");
            let SimulationTransition::Complete { position, .. } =
                root.fork_after(answer, 1_000_000).unwrap()
            else {
                panic!("Learn choice must complete");
            };
            root = position;
        }
        for _ in 0..3 {
            let actions = root.legal_actions(1024).unwrap();
            let pass = actions
                .actions
                .iter()
                .find(|action| matches!(action.kind, SimulationActionKind::Pass))
                .expect("priority after Learn");
            let SimulationTransition::Complete { position, .. } =
                root.fork_after(pass, 1_000_000).unwrap()
            else {
                panic!("priority action must complete");
            };
            root = position;
        }
        let graph = root.recipient_graph(viewer).unwrap();
        assert!(graph.stack.is_empty());
        assert_eq!(
            graph
                .players
                .iter()
                .find(|player| player.id == PlayerId(2))
                .unwrap()
                .life
                .get(),
            18
        );
    }
}
