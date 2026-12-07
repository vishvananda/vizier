//! Recipient impact: a live static top reveal uses the shared region visibility
//! owner and the typed library-top permission decoder. The positive/negative
//! foundations below exercise both viewers, wire round trips, independent roots,
//! draw and removal actions, and absence of a new casting permission.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{Hash256, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{MagicEngine, SemanticLocation, SemanticRegionHandle, ViewerProjection};

fn source(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../../compliance/cases/foundation/05-effects/library-top-reveal-{name}.mtg",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn execute(source: &str) -> crate::ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap()
    });
    let parsed = parse_input(source, "library-reveal.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    assert!(executed.report.replay_checked);
    executed
}

fn visible(engine: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> Vec<vizier_core::ObjectId> {
    let mut projection = ViewerProjection::for_player_view(viewer, 1);
    engine
        .project_with(&mut projection)
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(owner))
        .unwrap()
        .cards
        .iter()
        .map(|card| projection.resolve(card.handle).unwrap())
        .collect()
}

fn round_trip_and_rebuild(engine: &MagicEngine, viewer: PlayerId) {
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
    let view = engine
        .player_view(
            &mut ViewerProjection::for_player_view(viewer, 7),
            cursor,
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap();
    assert_eq!(
        vizier_magic_wire::decode_player_view(
            &vizier_magic_wire::encode_player_view(&view).unwrap(),
            engine.card_pack()
        )
        .unwrap(),
        view
    );
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let rebuilt = crate::player_view_sequence_tests::rebuild(engine, &graph).unwrap();
    let again = rebuilt.semantic_reference_graph(viewer).unwrap();
    assert_eq!(again.visible_library, graph.visible_library);
    assert_eq!(again.library_top_look, graph.library_top_look);
}

pub(crate) fn live_reveal_exposes_only_current_controllers_top_and_revokes_with_source() {
    for (name, shown) in [
        ("current", Some("top")),
        ("control", Some("top")),
        ("changing", Some("bottom")),
        ("inactive", None),
        ("departure", None),
        ("empty", None),
    ] {
        let executed = execute(&source(name));
        let engine = &executed.fixture.engine;
        let a = executed.fixture.players["A"];
        let b = executed.fixture.players["B"];
        for viewer in [a, b] {
            assert_eq!(
                visible(engine, viewer, a),
                shown
                    .map(|alias| executed.fixture.objects[alias])
                    .into_iter()
                    .collect::<Vec<_>>(),
                "{name} {viewer:?}"
            );
            assert!(
                visible(engine, viewer, b).is_empty(),
                "other library {name}"
            );
            round_trip_and_rebuild(engine, viewer);
        }
    }
}

pub(crate) fn canonical_and_foundation_actions_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/library-top-reveal-current", 0),
        ("foundation/05-effects/library-top-reveal-control", 0),
        ("foundation/05-effects/library-top-reveal-changing", 0),
        ("foundation/05-effects/library-top-reveal-inactive", 0),
        ("foundation/05-effects/library-top-reveal-departure", 0),
        ("foundation/05-effects/library-top-reveal-empty", 0),
        ("foundation/05-effects/library-top-reveal-no-cast", 1),
    ]);
}

pub(crate) fn goblin_spy_canonical_case_agrees_through_both_boundaries() {
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(include_str!(
        "../../../fixtures/cards/foundation/library-top-reveal-exemplar.jsonl"
    ))
    .unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Goblin Spy", "Dragon Hatchling", "Reach Through Mists"],
        &[oracle],
    )
    .unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let source = include_str!("../../../compliance/cases/sets/INV/goblin-spy.mtg")
            .replace("tags = [", "tags = [\"boundary:recipient-root-order\", ");
        let parsed = parse_input(&source, "goblin-spy.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result =
            crate::execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
                .unwrap();
        assert_eq!(result.report.category, CaseCategory::Legal);
        assert!(result.report.replay_checked);
        let output =
            crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
        for fact in include_str!("../../../compliance/cases/sets/INV/goblin-spy.check")
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: {fact}\n{output}"
            );
        }
        for viewer in result.fixture.engine.players() {
            assert_eq!(
                visible(&result.fixture.engine, viewer, result.fixture.players["A"]).len(),
                1
            );
            round_trip_and_rebuild(&result.fixture.engine, viewer);
        }
    }
}

pub(crate) fn live_reveal_tracks_control_phasing_and_multiple_sources() {
    let base = source("current");
    for (setup, reveal_a, reveal_b) in [
        (base.replace("controller = A; zone = battlefield;", "controller = B; zone = battlefield;"), false, true),
        (base.replace("zone = battlefield;", "zone = battlefield; phased_out = true;"), false, false),
        (base.replace("card \"Goblin Spy\" as $source", "card \"Yoked Ox\" as $source"), false, false),
        (source("departure").replace("state {", "state { card \"Goblin Spy\" as $second { owner = A; controller = A; zone = battlefield; }"), true, false),
    ] {
        let result = execute(&setup);
        for viewer in result.fixture.engine.players() {
            for (owner, shown) in [(result.fixture.players["A"], reveal_a), (result.fixture.players["B"], reveal_b)] {
                assert_eq!(visible(&result.fixture.engine, viewer, owner).len(), usize::from(shown));
            }
            round_trip_and_rebuild(&result.fixture.engine, viewer);
        }
    }
}

pub(crate) fn reveal_does_not_leak_deeper_cards_or_authorize_a_foreign_private_look() {
    let base = source("current").replace(
        "card \"Urza's Bauble\" as $other_bottom;",
        "card \"Fervor\" as $other_bottom;",
    );
    let twin = base
        .replace(
            "card \"Urza's Bauble\" as $bottom;",
            "card \"Fervor\" as $bottom;",
        )
        .replace(
            "card \"Fervor\" as $other_bottom;",
            "card \"Urza's Bauble\" as $other_bottom;",
        );
    assert_ne!(twin, base);
    let first = execute(&base);
    let second = execute(&twin);
    for viewer in first.fixture.engine.players() {
        assert_eq!(
            first
                .fixture
                .engine
                .semantic_reference_graph(viewer)
                .unwrap(),
            second
                .fixture
                .engine
                .semantic_reference_graph(viewer)
                .unwrap()
        );
    }
    let private = execute(&source("current")
        .replace("state {", "definitions { card @private { name = \"Private Library Look\"; types = [artifact]; oracle_text = \"You may look at the top card of your library any time.\"; } }\nstate {")
        .replace("card \"Goblin Spy\" as $source", "card @private as $source"));
    let a = private.fixture.players["A"];
    let b = private.fixture.players["B"];
    let mut forged = private.fixture.engine.semantic_reference_graph(b).unwrap();
    assert!(forged.library_top_look.is_empty());
    forged.library_top_look.push(a);
    assert!(
        forged
            .validate_library_permissions(private.fixture.engine.card_pack())
            .is_err()
    );
    let mut forged = first.fixture.engine.semantic_reference_graph(b).unwrap();
    forged.battlefield[0].characteristics.abilities.clear();
    assert!(
        forged
            .validate_library_permissions(first.fixture.engine.card_pack())
            .is_err()
    );
}

pub(crate) fn reveal_survives_paid_draw_action_and_payment_root() {
    let source =
        source("changing").replace("tags = [", "tags = [\"boundary:recipient-root-order\", ");
    let compiler = CasePackCompiler::for_named_cards(&["Island"]).unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let parsed = parse_input(&source, "paid-public-top.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result =
            crate::execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
                .unwrap();
        assert_eq!(result.report.category, CaseCategory::Legal);
        assert!(result.report.replay_checked);
        for viewer in result.fixture.engine.players() {
            assert_eq!(
                visible(&result.fixture.engine, viewer, result.fixture.players["A"]),
                [result.fixture.objects["bottom"]]
            );
            round_trip_and_rebuild(&result.fixture.engine, viewer);
        }
    }
}

#[test]
fn inspected_top_placement_discloses_only_to_the_chooser() {
    use crate::player_view_sequence_tests::{pass, payment, submit};
    use vizier_magic::{AbilityActivation, MagicCommand};

    let source = include_str!("../../../compliance/cases/sets/CLB/lantern-of-revealing.mtg");
    let parsed = parse_input(source, "lantern-of-revealing.mtg").unwrap();
    let pack = CasePackCompiler::for_named_cards(&["Lantern of Revealing", "Forest", "Plains"])
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let chooser = fixture.players["A"];
    let opponent = fixture.players["B"];
    let top = fixture.objects["top"];
    let mut engine = fixture.engine;
    engine.set_execution_mode(vizier_magic::ExecutionMode::Checked);
    submit(
        &mut engine,
        chooser,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: fixture.objects["lantern"],
                ability_ordinal: 1,
            },
        },
    );
    if engine.pending_payment().is_some() {
        payment(&mut engine, true);
    }
    pass(&mut engine);
    pass(&mut engine);

    for declined in [false, true] {
        let pending = engine.pending_object_choice_decision().unwrap();
        assert_eq!(pending.candidates, [top]);
        let chooser_view = engine.semantic_reference_graph(chooser).unwrap();
        let choice = chooser_view.pending_object_choice.unwrap();
        assert!(choice.explicit_look);
        assert_eq!(choice.ordered_inspection, choice.candidates);
        assert_eq!(choice.chosen.len(), usize::from(declined));
        let opponent_view = engine.semantic_reference_graph(opponent).unwrap();
        assert!(opponent_view.is_private_wait_for(opponent));
        assert!(opponent_view.visible_library.is_empty());
        assert!(visible(&engine, opponent, chooser).is_empty());
        if !declined {
            submit(&mut engine, chooser, pending.cancel());
        }
    }
}
