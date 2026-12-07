//! Source-backed craft proofs execute through the canonical compliance adapter.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

fn run(name: &str) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = match name {
        "granted-abilities" | "once-per-turn" | "two-minimum" => root
            .join("src/testdata")
            .join(format!("craft-activated-{name}-original.mtg")),
        _ => root
            .join("../../compliance/cases/foundation/05-effects")
            .join(format!("craft-activated-{name}.mtg")),
    };
    let source = std::fs::read_to_string(&path).unwrap();
    let check = std::fs::read_to_string(path.with_extension("check")).unwrap();
    let parsed = parse_input(&source, path.to_str().unwrap()).unwrap();
    let compiler = CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/foundation-craft-activated.jsonl"
    ))
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{name}: {error:?}"));
    assert_eq!(
        result.report.category,
        if check.starts_with("legal;") {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{name}: {:?}",
        result.report
    );
    if result.report.category == CaseCategory::Legal {
        assert!(result.report.replay_checked, "{name}: replay");
    }
    if result.report.category == CaseCategory::Illegal {
        assert_eq!(
            result.report.outcomes.last().unwrap().action_index as usize,
            input.actions.len() - 1,
            "{name}: the intended final action must be refused"
        );
    }
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    for assertion in check
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;" && *line != "illegal;")
    {
        let holds = if let Some(field) = assertion.strip_suffix(" = absent;") {
            let prefix = format!("{field} = ");
            !output.lines().any(|line| line.starts_with(&prefix))
        } else {
            output.lines().any(|line| line == assertion)
        };
        assert!(holds, "{name}: expected {assertion}\n{output}");
    }
}

pub(crate) fn material_threshold_and_predicate_cases_match() {
    for name in [
        "mixed-four",
        "five",
        "three-near-miss",
        "land-near-miss",
        "static-near-miss",
        "trigger-near-miss",
    ] {
        run(name);
    }
}

#[test]
fn unprinted_two_activated_material_minimum_keeps_exact_recipe() {
    run("two-minimum");
}

#[test]
fn unprinted_many_creature_recipe_refuses_a_mixed_material_list_on_both_boundaries() {
    let source = include_bytes!("testdata/craft-many-creatures-near-miss-original.mtg").as_slice();
    assert_eq!(
        include_str!("testdata/craft-many-creatures-near-miss-original.check").trim(),
        "illegal;"
    );
    let mut oracle = include_str!("../../../fixtures/cards/foundation-craft.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    oracle.extend(
        include_str!("testdata/craft-many-creatures-near-miss-oracle.jsonl")
            .lines()
            .map(|line| serde_json::from_str(line).unwrap()),
    );
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(&[source], &oracle)
        .expect("compile the exact unbounded creature recipe");
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = run(source, "craft-many-creatures-near-miss-original", path);
        assert_eq!(result.code, 1, "{path:?}: {:?}", result.output);
        let diagnostic = String::from_utf8_lossy(&result.output);
        assert_eq!(
            diagnostic.trim(),
            "chosen object cannot pay the additional cost",
            "{path:?}"
        );
    }
}

#[test]
fn unprinted_distinct_creature_type_slots_keep_exact_material_assignment_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "craft-distinct-materials-original",
        include_bytes!("testdata/craft-distinct-materials-original.mtg").as_slice(),
        include_str!("testdata/craft-distinct-materials-original.check"),
    )]);
}

pub(crate) fn granted_ability_instances_and_stack_copy_match() {
    run("granted-abilities");
}

pub(crate) fn activation_limits_and_restricted_mana_match() {
    for name in [
        "once-per-turn",
        "restricted-mana-activation",
        "restricted-mana-spell-near-miss",
        "mana-not-copied",
        "opponent-not-copied",
    ] {
        run(name);
    }
}

#[test]
fn unprinted_two_activated_material_minimum_matches_both_boundaries() {
    let source = include_bytes!("testdata/craft-activated-two-minimum-original.mtg");
    let check = include_str!("testdata/craft-activated-two-minimum-original.check");
    let oracle = include_str!("../../../fixtures/cards/foundation-craft-activated.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    let mut execute =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source.as_slice()], &oracle)
            .expect("compile the exact hypothetical craft recipe");
    let native = execute(source, "craft-two-minimum", crate::ExecutionPath::Native);
    let recipient = execute(
        source,
        "craft-two-minimum",
        crate::ExecutionPath::PlayerView,
    );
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
    assert_eq!(recipient.output, native.output);
    let output = std::str::from_utf8(&native.output).unwrap();
    assert_eq!(check.lines().next(), Some("legal;"));
    for fact in check.lines().skip(1).filter(|line| !line.is_empty()) {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(output, fact),
            "missing {fact}: {output}"
        );
    }
}

#[test]
fn unprinted_fixed_two_artifact_recipe_preserves_payment_and_refusal_on_both_boundaries() {
    let positive =
        include_bytes!("testdata/craft-fixed-two-original/craft-fixed-materials.mtg").as_slice();
    let negative =
        include_bytes!("testdata/craft-fixed-two-original/craft-fixed-count-near-miss.mtg")
            .as_slice();
    let oracle = include_str!("../../../fixtures/cards/foundation-craft.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[positive, negative], &oracle)
            .unwrap();
    let native = run(positive, "fixed-two", crate::ExecutionPath::Native);
    let player = run(positive, "fixed-two", crate::ExecutionPath::PlayerView);
    assert_eq!(native.code, 0, "{:?}", native.output);
    assert_eq!(player.code, 0, "{:?}", player.output);
    assert_eq!(native.output, player.output);
    let output = std::str::from_utf8(&native.output).unwrap();
    for fact in include_str!("testdata/craft-fixed-two-original/craft-fixed-materials.check")
        .lines()
        .skip(1)
        .filter(|line| !line.is_empty())
    {
        assert!(
            crate::player_view_retained_cost_tests::private_fact_matches(output, fact),
            "missing {fact}: {output}"
        );
    }
    assert_eq!(
        include_str!("testdata/craft-fixed-two-original/craft-fixed-count-near-miss.check").trim(),
        "illegal;"
    );
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = run(negative, "fixed-two-near-miss", path);
        assert_eq!(result.code, 1, "{path:?}: {:?}", result.output);
        let diagnostic = String::from_utf8_lossy(&result.output);
        match path {
            crate::ExecutionPath::Native => assert_eq!(diagnostic.trim(), "cannot_pay"),
            crate::ExecutionPath::PlayerView => assert!(
                diagnostic.contains("InvalidAction") && diagnostic.contains("ChoosePayment"),
                "{diagnostic}"
            ),
        }
    }
}
