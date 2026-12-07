//! Generic foundation and canonical Oracle proofs through native and serialized `PlayerView` execution.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn verify(compiler: &CasePackCompiler, source: &str, expected: &str) {
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let source = if path == ExecutionPath::PlayerView {
            source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
        } else {
            source.to_owned()
        };
        let parsed = parse_input(&source, "flash-cleanup-proof.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result =
            match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path) {
                Ok(result) => result,
                Err(error)
                    if path == ExecutionPath::PlayerView && expected.starts_with("illegal;") =>
                {
                    assert_eq!(error.kind(), crate::ComplianceErrorKind::RecipientRejected);
                    continue;
                }
                Err(error) => panic!("{path:?}: {error}\n{source}"),
            };
        assert_eq!(
            result.report.category,
            if expected.starts_with("illegal;") {
                CaseCategory::Illegal
            } else {
                CaseCategory::Legal
            },
            "{path:?}: {:?}\n{source}",
            result.report
        );
        if result.report.category == CaseCategory::Legal {
            assert!(result.report.replay_checked);
            let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            for fact in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}\n{output}"
                );
            }
        }
    }
}

macro_rules! proof {
    ($compiler:expr, $slug:literal) => {
        verify(
            $compiler,
            include_str!(concat!(
                "../../../compliance/cases/foundation/flash-cleanup/",
                $slug,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/foundation/flash-cleanup/",
                $slug,
                ".check"
            )),
        );
    };
}

#[test]
fn conditional_cleanup_variants_agree_through_both_recipients() {
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    proof!(&compiler, "cleanup-trigger");
    proof!(&compiler, "cleanup-sacrifice");
    proof!(&compiler, "nonempty-main-stack");
    proof!(&compiler, "opponent-turn");
    proof!(&compiler, "repeat-cleanup");
    proof!(&compiler, "changed-controller");
}

#[test]
fn casting_and_incarnation_near_misses_agree_through_both_recipients() {
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    proof!(&compiler, "sorcery-near-miss");
    proof!(&compiler, "plain-near-miss");
    proof!(&compiler, "returned-near-miss");
    proof!(&compiler, "not-cast-near-miss");
}

fn exemplar_compiler() -> CasePackCompiler {
    let sources = include_str!("../../../fixtures/cards/foundation/flash-cleanup-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    CasePackCompiler::for_named_cards_with_sources(
        &[
            "Parapet",
            "Blessed Wine",
            "Wastes",
            "Balduvian Bears",
            "Aven Envoy",
            "Urza's Bauble",
            "Mystic Veil",
            "Spider Climb",
            "Soar",
            "Gloomwidow",
            "Whitesun's Passage",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &sources,
    )
    .unwrap()
}

pub(crate) fn parapet_agrees_through_both_recipients() {
    verify(
        &exemplar_compiler(),
        include_str!("../../../compliance/cases/sets/VIS/parapet.mtg"),
        include_str!("../../../compliance/cases/sets/VIS/parapet.check"),
    );
}

pub(crate) fn mystic_veil_agrees_through_both_recipients() {
    verify(
        &exemplar_compiler(),
        include_str!("../../../compliance/cases/sets/VIS/mystic-veil.mtg"),
        include_str!("../../../compliance/cases/sets/VIS/mystic-veil.check"),
    );
}

pub(crate) fn spider_climb_agrees_through_both_recipients() {
    verify(
        &exemplar_compiler(),
        include_str!("../../../compliance/cases/sets/VIS/spider-climb.mtg"),
        include_str!("../../../compliance/cases/sets/VIS/spider-climb.check"),
    );
}

pub(crate) fn soar_agrees_through_both_recipients() {
    verify(
        &exemplar_compiler(),
        include_str!("../../../compliance/cases/sets/MIR/soar.mtg"),
        include_str!("../../../compliance/cases/sets/MIR/soar.check"),
    );
}
