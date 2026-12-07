//! The entry designation and per-creature attack capture cross recipient boundaries.
use crate::monarch_foundation_tests::assert_case;

pub(crate) fn enchantment_entry_histories() {
    for case in ["enchantment-entry-draw", "enchantment-unrelated-entry"] {
        assert_case(case);
    }
}

pub(crate) fn enchantment_source_departure() {
    assert_case("enchantment-source-departure");
}

pub(crate) fn enchantment_repeated_acquisition() {
    for case in ["enchantment-entry-transfer", "enchantment-repeated-entry"] {
        assert_case(case);
    }
}

pub(crate) fn attacked_controller_defenders_agree_through_player_view() {
    for case in [
        "attacked-controller-player-and-walker",
        "attacked-controller-near-miss",
        "attacked-controller-not-owner",
    ] {
        assert_case(case);
    }
}

pub(crate) fn attacked_controller_lifetimes_agree_through_player_view() {
    for case in [
        "attacked-controller-changed",
        "attacked-controller-departed",
        "attacked-controller-source-departed",
    ] {
        assert_case(case);
    }
}

pub(crate) fn marchesas_decree_agrees_through_player_view() {
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/marchesa-s-decree.jsonl"
    ))
    .unwrap();
    let source = include_str!("../../../compliance/cases/sets/CN2/marchesa-s-decree.mtg");
    let parsed = crate::parse_input(source, "set.CN2.marchesa-s-decree").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let executed = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "{:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
        let output =
            crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
        for fact in include_str!("../../../compliance/cases/sets/CN2/marchesa-s-decree.check")
            .lines()
            .filter(|line| line.contains(" = "))
        {
            assert!(
                output.lines().any(|line| line == fact),
                "missing {fact}: {output}"
            );
        }
        observations.push(output);
    }
    assert_eq!(observations[0], observations[1]);
}

fn held_prefix(source: &str) -> vizier_magic::MagicEngine {
    use vizier_protocol::vizier::test::compliance::v1::action::Kind;
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "monarch enchantment root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    let count = if matches!(input.actions[0].kind, Some(Kind::DeclareAttackers(_))) {
        2
    } else {
        1
    };
    input.actions.truncate(count);
    match input.actions[0].kind.as_mut().unwrap() {
        Kind::Cast(cast) => cast.hold = true,
        Kind::DeclareAttackers(attack) => attack.hold = true,
        other => panic!("unexpected root action: {other:?}"),
    }
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let result = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.category,
        crate::CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    result.fixture.engine
}

pub(crate) fn entry_and_attack_captures_roundtrip_and_resolve_from_both_recipient_roots() {
    use crate::player_view_sequence_tests::{checkpoint, pass, rebuild};
    use vizier_core::PlayerId;
    for source in [
        include_str!("../../../compliance/cases/foundation/monarch/enchantment-entry-draw.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/monarch/attacked-controller-player-and-walker.mtg"
        ),
    ] {
        let mut engine = held_prefix(source);
        // The paid spell, its entry trigger, and each attack trigger are independently rebuildable.
        for _ in 0..3 {
            let _ = checkpoint(&engine);
            for viewer in [PlayerId(1), PlayerId(2)] {
                let graph = engine.semantic_reference_graph(viewer).unwrap();
                let mut root = rebuild(&engine, &graph)
                    .unwrap_or_else(|error| panic!("monarch root for {viewer:?}: {error:?}"));
                let mut native = engine.clone();
                for _ in 0..2 {
                    pass(&mut native);
                    pass(&mut root);
                }
                for recipient in [PlayerId(1), PlayerId(2)] {
                    let expected = native.semantic_reference_graph(recipient).unwrap();
                    let actual = root.semantic_reference_graph(recipient).unwrap();
                    assert_eq!(actual.players, expected.players);
                    assert_eq!(actual.stack.len(), expected.stack.len());
                    assert_eq!(actual.battlefield.len(), expected.battlefield.len());
                }
            }
            pass(&mut engine);
            pass(&mut engine);
        }
    }
}
