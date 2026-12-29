//! The printed watcher retains its original dealer through independent roots.
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::DecisionValue;
use vizier_magic::{
    MagicCommand, MagicEngine, MagicOutcome, SemanticLocation, SemanticRegionHandle,
    SimulationError, ViewerProjection,
};

fn lurker() -> vizier_content_magic::CardSource {
    serde_json::from_str(include_str!("testdata/long-river-lurker.jsonl")).unwrap()
}

fn pending() -> MagicEngine {
    let source = include_str!("../../../compliance/cases/sets/BLB/long-river-lurker-blink.mtg");
    let prefix = format!(
        "{}\n}}",
        source
            .split_once("  A choose for $lurker choice 0 = true;")
            .unwrap()
            .0
    );
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &["Long River Lurker", "Grizzly Bears"],
        &[lurker()],
    )
    .unwrap();
    let parsed = crate::parse_input(&prefix, "watched dealer choice").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    let engine = executed.fixture.engine;
    assert!(engine.pending_value_decision().is_some());
    engine
}

fn view(engine: &MagicEngine, player: PlayerId) -> (vizier_magic::PlayerView, ViewerProjection) {
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: player,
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
    let original = engine
        .player_view(&mut projection, cursor, |owner, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(owner.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let decoded = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&original).unwrap(),
        engine.card_pack(),
    )
    .unwrap();
    assert_eq!(original, decoded);
    (decoded, projection)
}

#[test]
fn printed_lurker_cases_replay_at_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_cases_with_oracle(
        &[
            ("sets/BLB/long-river-lurker-blink", 0),
            ("sets/BLB/long-river-lurker-decline", 0),
            ("sets/BLB/long-river-lurker-unblockable", 1),
            ("sets/BLB/long-river-lurker-return-replaced", 0),
            ("sets/BLB/long-river-lurker-watched-gone", 0),
            ("sets/BLB/long-river-lurker-gone-before-trigger", 0),
            ("sets/BLB/long-river-lurker-new-incarnation", 0),
            ("sets/BLB/long-river-lurker-frog-ward", 0),
            ("sets/BLB/long-river-lurker-own-ward", 0),
            ("sets/BLB/long-river-lurker-nonfrog", 0),
        ],
        &[lurker()],
    );
}

#[test]
fn watched_dealer_choice_continues_from_serialized_root() {
    for answer in [false, true] {
        let mut native = pending();
        let chooser = PlayerId(1);
        let observer = PlayerId(2);
        let (visible, projection) = view(&native, chooser);
        let hypothesis =
            crate::recipient_root_case_audit::known_hypothesis(&native, &visible, &projection)
                .unwrap();
        let mut forged = visible.recipient().graph().clone();
        let candidates = &mut forged.pending_value_choice.as_mut().unwrap().candidates;
        candidates.push(DecisionValue::Bool(true));
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([220; 16]),
                [220; 32],
                native.card_pack().clone(),
                &forged,
                &hypothesis
            )
            .is_err()
        );
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([221; 16]),
            [221; 32],
            native.card_pack().clone(),
            visible.recipient().graph(),
            &hypothesis,
        )
        .unwrap();
        let (other, projection) = view(&native, observer);
        assert!(other.recipient().graph().pending_value_choice.is_none());
        let other_hypothesis =
            crate::recipient_root_case_audit::known_hypothesis(&native, &other, &projection)
                .unwrap();
        assert!(matches!(
            MagicEngine::from_semantic_graph(
                MatchId([222; 16]),
                [222; 32],
                native.card_pack().clone(),
                other.recipient().graph(),
                &other_hypothesis
            ),
            Err(SimulationError::IncompleteKnowledge)
        ));
        let decision = root.pending_value_decision().unwrap();
        let command = MagicCommand::ChooseValue {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            value: DecisionValue::Bool(answer),
        };
        let mut projection = ViewerProjection::for_player_view(chooser, 7);
        let action = root
            .player_view_action_for_command(&mut projection, chooser, &command)
            .unwrap();
        let action = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&action),
        )
        .unwrap();
        let (meta, bound) = root
            .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(9300))
            .unwrap();
        assert!(matches!(
            root.submit(meta, bound),
            MagicOutcome::Committed(_)
        ));
        assert!(
            root.player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(9301))
                .is_err()
        );
        let decision = native.pending_value_decision().unwrap();
        crate::player_view_sequence_tests::submit(
            &mut native,
            chooser,
            MagicCommand::ChooseValue {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                value: DecisionValue::Bool(answer),
            },
        );
        for player in [chooser, observer] {
            assert_eq!(
                native.semantic_reference_graph(player).unwrap(),
                root.semantic_reference_graph(player).unwrap()
            );
            let (after, projection) = view(&root, player);
            let hypothesis =
                crate::recipient_root_case_audit::known_hypothesis(&root, &after, &projection)
                    .unwrap();
            MagicEngine::from_semantic_graph(
                MatchId([223; 16]),
                [223; 32],
                root.card_pack().clone(),
                after.recipient().graph(),
                &hypothesis,
            )
            .unwrap();
        }
    }
}
