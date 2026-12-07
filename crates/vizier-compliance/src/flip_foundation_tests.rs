//! Recipient impact: the existing `Flipped` face fact and `FaceStateChanged` event
//! are reused by the new shared `FlipObject` action and `SourceHasKeyword` state
//! observation. Cases cover trigger capture, resolution, characteristic changes
//! and departure. Paired execution uses serialized views and issued intents;
//! both viewers' independent roots are tested with a pending flip and after it.
//! Owners: `compiler_flip`, `game::flip` and `game::triggers_state`.
//! Positive proof: `foundation.effects.flip_keyword_state`,
//! `foundation.effects.flip_repeated`, `foundation.effects.flip_noncreature`,
//! `foundation.effects.flip_departure` and `foundation.effects.flip_condition_lost`.
//! Negative proof: `foundation.effects.flip_no_keyword`.
//! Unified integration checkout admission remains unverified.
use crate::ExecutionPath;

const SUFFIXES: [&str; 6] = [
    "keyword-state",
    "no-keyword",
    "repeated",
    "noncreature",
    "departure",
    "condition-lost",
];

fn source(suffix: &str) -> (String, String) {
    let path = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects"
    ))
    .join(format!("flip-{suffix}.mtg"));
    (
        std::fs::read_to_string(&path).unwrap(),
        path.to_string_lossy().into_owned(),
    )
}

pub(crate) fn flip_foundation_agrees_through_serialized_player_views() {
    let mut sources = SUFFIXES
        .iter()
        .map(|suffix| source(suffix))
        .collect::<Vec<_>>();
    let exemplar = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/CHK/student-of-elements-tobita-master-of-winds.mtg"
    ));
    sources.push((
        std::fs::read_to_string(exemplar).unwrap(),
        exemplar.to_string_lossy().into_owned(),
    ));
    let rune_tail: vizier_content_magic::CardSource =
        serde_json::from_str(include_str!("testdata/rune-tail-oracle.json")).unwrap();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &sources
            .iter()
            .map(|(source, _)| source.as_bytes())
            .collect::<Vec<_>>(),
        &[rune_tail],
    )
    .unwrap();
    for (source, name) in sources {
        let native = run(source.as_bytes(), &name, ExecutionPath::Native);
        let recipient = run(source.as_bytes(), &name, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output, "{name}");
        let check =
            std::fs::read_to_string(std::path::Path::new(&name).with_extension("check")).unwrap();
        let observation = String::from_utf8_lossy(&native.output);
        for assertion in check.lines().filter(|line| !line.is_empty()) {
            assert!(
                observation.contains(assertion),
                "{name}: missing {assertion}\n{observation}"
            );
        }
    }
}

pub(crate) fn pending_and_resolved_flip_rebuild_for_both_recipients() {
    use crate::player_view_sequence_tests::{checkpoint, pass, rebuild};
    const STUDENT: &str = "Student of Elements // Tobita, Master of Winds";
    let (quiet, quiet_name) = source("no-keyword");
    let compiler = crate::CasePackCompiler::for_named_cards(&[STUDENT]).unwrap();
    let parsed = crate::parse_input(&quiet, &quiet_name).unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let initial = crate::build_fixture(&input, pack).unwrap().engine;
    for player in initial.players() {
        let graph = initial.semantic_reference_graph(player).unwrap();
        let root = rebuild(&initial, &graph).unwrap();
        assert_eq!(root.semantic_reference_graph(player).unwrap(), graph);
    }
    let (source, name) = source("keyword-state");
    let parsed = crate::parse_input(&source, &name).unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        STUDENT,
        "Levitation",
        "Balduvian Bears",
        "Gloomwidow",
        "Demystify",
    ])
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let object = fixture.objects["subject"];
    let mut engine = fixture.engine;
    let initial = engine
        .state()
        .active_object(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face
        .clone();
    pass(&mut engine);
    for stage in 1..=3 {
        if stage == 1 {
            assert!(engine.state().active_objects().any(|(_, object)| matches!(
                object.role,
                vizier_magic::state::ObjectRole::StackAbility(_)
            )));
        }
        if stage == 3 {
            let flipped = &engine
                .state()
                .active_object(object)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .face;
            assert_eq!(
                flipped.orientation,
                vizier_magic::state::FaceOrientation::Flipped
            );
            assert_ne!(initial.face, flipped.face);
        }
        for player in engine.players() {
            let graph = engine.semantic_reference_graph(player).unwrap();
            let mut root = rebuild(&engine, &graph).unwrap();
            assert_eq!(root.semantic_reference_graph(player).unwrap(), graph);
            let mut native = checkpoint(&engine);
            assert_eq!(native.semantic_reference_graph(player).unwrap(), graph);
            if stage == 1 {
                pass(&mut native);
                pass(&mut native);
                pass(&mut root);
                pass(&mut root);
                for viewer in engine.players() {
                    assert_eq!(
                        root.semantic_reference_graph(viewer).unwrap(),
                        native.semantic_reference_graph(viewer).unwrap()
                    );
                }
            }
        }
        if stage < 3 {
            pass(&mut engine);
        }
    }
}

#[test]
fn printed_rune_tail_flips_after_life_drops_and_protects_only_own_creatures() {
    let source =
        include_bytes!("../../../compliance/cases/foundation/05-effects/flip-noncreature.mtg");
    let oracle: vizier_content_magic::CardSource =
        serde_json::from_str(include_str!("testdata/rune-tail-oracle.json")).unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source], &[oracle]).unwrap();
    let native = run(source, "rune-tail-life-drop", ExecutionPath::Native);
    let recipient = run(source, "rune-tail-life-drop", ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let output = String::from_utf8_lossy(&native.output);
    for fact in [
        "$subject.name = \"Rune-Tail's Essence\";",
        "$subject.card_types = [\"Enchantment\"];",
        "$ally.zone = battlefield;",
        "$ally.damage = 0;",
        "$enemy.zone = B.graveyard;",
        "A.life = 25;",
        "B.life = 18;",
    ] {
        assert!(output.contains(fact), "missing {fact}: {output}");
    }
}

#[test]
fn printed_rune_tail_pending_flip_rebuilds_for_each_recipient() {
    use crate::player_view_sequence_tests::{checkpoint, pass, rebuild};
    let source =
        include_str!("../../../compliance/cases/foundation/05-effects/flip-noncreature.mtg");
    let oracle: vizier_content_magic::CardSource =
        serde_json::from_str(include_str!("testdata/rune-tail-oracle.json")).unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Rune-Tail, Kitsune Ascendant // Rune-Tail's Essence",
            "Balduvian Bears",
            "Lightning Bolt",
            "Fault Line",
        ],
        &[oracle],
    )
    .unwrap();
    let parsed = crate::parse_input(source, "rune-tail-root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let subject = fixture.objects["subject"];
    let mut engine = fixture.engine;
    pass(&mut engine);
    assert!(engine.state().active_objects().any(|(_, object)| matches!(
        object.role,
        vizier_magic::state::ObjectRole::StackAbility(_)
    )));
    for player in engine.players() {
        let graph = engine.semantic_reference_graph(player).unwrap();
        let mut root = rebuild(&engine, &graph).unwrap();
        assert_eq!(root.semantic_reference_graph(player).unwrap(), graph);
        let mut native = checkpoint(&engine);
        pass(&mut native);
        pass(&mut native);
        pass(&mut root);
        pass(&mut root);
        for viewer in engine.players() {
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap(),
                native.semantic_reference_graph(viewer).unwrap()
            );
        }
        assert_eq!(
            native
                .state()
                .active_object(subject)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .face
                .orientation,
            vizier_magic::state::FaceOrientation::Flipped
        );
    }
}

#[test]
fn original_repeated_flip_activation_stays_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "flip-repeated-migration-original",
        include_bytes!("testdata/flip-repeated-migration-original.mtg").as_slice(),
        include_str!("testdata/flip-repeated-migration-original.check"),
    )]);
}
