//! Native/recipient paired proof through serialized views and independent roots.
use crate::CasePackCompiler;
pub(crate) fn assert_suite() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Angelic Field Marshal",
        "Armored Warhorse",
        "Bilbo's Deadly Slice",
        "Freyalise, Llanowar's Fury",
        "Isamaru, Hound of Konda",
        "Loyal Drake",
        "Loyal Guardian",
        "Loyal Subordinate",
        "Tigra, Feline Fury",
        "Unsummon",
        "Urza's Bauble",
        "Welding Jar",
    ])
    .unwrap();
    let mut failed = Vec::new();
    for (source, expected) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/lieutenant/noncreature-commander.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/lieutenant/noncreature-commander.check"
            ),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/counters.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/counters.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/draw.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/draw.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/foreign-commander.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/foreign-commander.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/late-entry.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/late-entry.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/lost-control.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/lost-control.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/no-designation.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/no-designation.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/opponent-life.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/opponent-life.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/opponent-turn.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/opponent-turn.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/phased-out.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/phased-out.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/resolution-loss.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/resolution-loss.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/static-bonus.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/static-bonus.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/static-loss.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/static-loss.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/lieutenant/static-return.mtg"),
            include_str!("../../../compliance/cases/foundation/lieutenant/static-return.check"),
        ),
    ] {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::commander_foundation_tests::run_using(&compiler, source, expected);
        }))
        .is_err()
        {
            failed.push(source.lines().nth(1).unwrap_or("case"));
        }
    }
    assert!(failed.is_empty(), "Failed lieutenant cases: {failed:?}");
}

pub(crate) fn assert_exemplars() {
    let sources = include_str!("../../../fixtures/cards/lieutenant-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Loyal Drake",
            "Loyal Subordinate",
            "Loyal Guardian",
            "Angelic Field Marshal",
        ],
        &sources,
    )
    .unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("../../../compliance/cases/sets/C18/loyal-drake.mtg"),
        include_str!("../../../compliance/cases/sets/C18/loyal-drake.check"),
    );
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("../../../compliance/cases/sets/C18/loyal-subordinate.mtg"),
        include_str!("../../../compliance/cases/sets/C18/loyal-subordinate.check"),
    );
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("../../../compliance/cases/sets/C14/angelic-field-marshal.mtg"),
        include_str!("../../../compliance/cases/sets/C14/angelic-field-marshal.check"),
    );
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("../../../compliance/cases/sets/C18/loyal-guardian.mtg"),
        include_str!("../../../compliance/cases/sets/C18/loyal-guardian.check"),
    );
    let single_block = include_str!("../../../compliance/cases/sets/C18/loyal-subordinate.mtg")
        .replace(", $second -> $subject", "");
    crate::commander_foundation_tests::run_using(&compiler, &single_block, "illegal;\n");
}

pub(crate) fn assert_boundary() {
    use crate::{build_fixture, elaborate_input, parse_input};
    use prost::Message;
    use vizier_core::MatchId;
    use vizier_magic::state::ZoneKind;
    use vizier_magic::{MagicEngine, SemanticRootHypothesis};
    let source = include_str!("../../../compliance/cases/foundation/lieutenant/draw.mtg");
    let parsed = parse_input(source, "commander-boundary.mtg").unwrap();
    let compiler = CasePackCompiler::for_named_cards(&[
        "Isamaru, Hound of Konda",
        "Loyal Drake",
        "Urza's Bauble",
    ])
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack.clone()).unwrap();
    for viewer in fixture.engine.players() {
        let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
        assert_eq!(graph.commanders.len(), 1);
        assert_eq!(graph.commanders[0].player, fixture.players["A"]);
        let bytes = vizier_magic_wire::encode_reference_graph(&graph).unwrap();
        assert_eq!(
            vizier_magic_wire::decode_reference_graph(&bytes, &pack).unwrap(),
            graph
        );
        let mut old =
            vizier_protocol::vizier::recipient::v1::ReferenceGraph::decode(bytes.as_slice())
                .unwrap();
        old.codec_version -= 1;
        assert!(vizier_magic_wire::decode_reference_graph(&old.encode_to_vec(), &pack).is_err());
        old.codec_version += 1;
        old.graph_schema -= 1;
        assert!(vizier_magic_wire::decode_reference_graph(&old.encode_to_vec(), &pack).is_err());
        let mut hypothesis = SemanticRootHypothesis {
            rights: fixture.engine.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        let flow = fixture.engine.state().active_flow_context().unwrap();
        for player in fixture.engine.players() {
            let cards = |kind| {
                flow.objects_in(flow.location(kind, Some(player)).unwrap())
                    .unwrap()
                    .iter()
                    .map(|id| {
                        fixture
                            .engine
                            .state()
                            .active_object(*id)
                            .unwrap()
                            .representation
                            .card_like()
                            .unwrap()
                            .card_definition()
                            .unwrap()
                    })
                    .collect::<Vec<_>>()
            };
            let mut library = cards(ZoneKind::Library);
            library.reverse();
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(player, cards(ZoneKind::Hand));
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([93; 16]),
            [17; 32],
            pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert!(
            vizier_magic::state::commander::controls_own_commander(
                root.state(),
                pack.catalog(),
                &vizier_magic::state::CharacteristicRules::default(),
                root.state().active_game_id(),
                fixture.players["A"]
            )
            .unwrap()
        );
        let mut duplicate = graph.clone();
        duplicate.commanders.push(duplicate.commanders[0].clone());
        assert!(vizier_magic_wire::encode_reference_graph(&duplicate).is_err());
        for (object, index, player) in [
            (graph.commanders[0].object, 1, fixture.players["A"]),
            (
                vizier_magic::AnalysisHandle(u64::MAX),
                0,
                fixture.players["A"],
            ),
            (graph.commanders[0].object, 0, vizier_core::PlayerId(999)),
        ] {
            let mut invalid = graph.clone();
            invalid.commanders[0] = vizier_magic::SemanticCommanderComponent {
                object,
                component_index: index,
                player,
                ..graph.commanders[0].clone()
            };
            assert!(
                MagicEngine::from_semantic_graph(
                    MatchId([93; 16]),
                    [17; 32],
                    pack.clone(),
                    &invalid,
                    &hypothesis
                )
                .is_err()
            );
        }
    }
    // A hidden commander has a record only in the recipient's permitted hand.
    let hidden = source.replace(
        "controller = A; zone = battlefield; commander = A;",
        "zone = hand; commander = A;",
    );
    let parsed = parse_input(&hidden, "hidden-commander.mtg").unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    assert_eq!(
        fixture
            .engine
            .semantic_reference_graph(fixture.players["A"])
            .unwrap()
            .commanders
            .len(),
        1
    );
    assert!(
        fixture
            .engine
            .semantic_reference_graph(fixture.players["B"])
            .unwrap()
            .commanders
            .is_empty()
    );
}
