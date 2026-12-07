//! The same Oracle fixtures execute natively and through independent recipient roots.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use prost::Message;

fn run(source: &str, expected: &str, compiler: &CasePackCompiler) {
    let parsed = parse_input(source, "deck-copies-foundation.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut texts = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
        let observed = observe(&executed, &input).unwrap();
        let decoded = vizier_protocol::vizier::test::compliance::v1::ComplianceObservation::decode(
            observed.encode_to_vec().as_slice(),
        )
        .unwrap();
        assert_eq!(decoded, observed);
        let text = serialize_observation(&decoded).unwrap();
        for assertion in expected.lines().filter(|s| !s.is_empty() && *s != "legal;") {
            assert!(
                text.lines().any(|line| line == assertion),
                "{path:?} missing {assertion}\n{text}"
            );
        }
        texts.push(text);
    }
    assert_eq!(texts[0], texts[1]);
}

pub(crate) fn permissions_and_scaled_counts_match_on_both_recipient_paths() {
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    macro_rules! fixture {
        ($name:literal) => {
            (
                include_str!(concat!(
                    "../../../compliance/cases/foundation/05-effects/",
                    $name,
                    ".mtg"
                )),
                include_str!(concat!(
                    "../../../compliance/cases/foundation/05-effects/",
                    $name,
                    ".check"
                )),
            )
        };
    }
    for (source, expected) in [
        fixture!("deck-copies-named-permission"),
        (
            include_str!("testdata/deck-copies-punctuated-name-original.mtg"),
            include_str!("testdata/deck-copies-punctuated-name-original.check"),
        ),
        fixture!("deck-copies-no-permission"),
        fixture!("other-controlled-subtype-count"),
        fixture!("other-controlled-subtype-count-zero"),
    ] {
        run(source, expected, &compiler);
    }
}

pub(crate) fn rat_colony_compiles_casts_and_scales_on_both_recipient_paths() {
    let source = serde_json::from_str(include_str!(
        "../../../fixtures/cards/deck-copies-exemplar.jsonl"
    ))
    .unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Rat Colony", "Mountain", "Swamp"],
        &[source],
    )
    .unwrap();
    run(
        include_str!("../../../compliance/cases/sets/DOM/rat-colony.mtg"),
        include_str!("../../../compliance/cases/sets/DOM/rat-colony.check"),
        &compiler,
    );
}

#[test]
fn punctuated_self_name_remains_exact_on_both_boundaries() {
    run(
        include_str!("testdata/deck-copies-punctuated-name-original.mtg"),
        include_str!("testdata/deck-copies-punctuated-name-original.check"),
        &CasePackCompiler::for_named_cards(&[]).unwrap(),
    );
}
