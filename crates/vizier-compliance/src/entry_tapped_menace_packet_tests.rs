//! Oracle fixtures exercise intrinsic entry replacement and conditional menace.
//!
//! Recipient impact: existing entry replacement and permanent-set keyword shapes
//! compose without new representation, visibility, cost or continuation support.
//! Shared compiler owners are `compiler_static_entry` and `compiler_static_conditional`.
//! Positive/negative proof: `foundation.effects.artifact_condition_menace_changes`
//! and `foundation.effects.artifact_condition_menace_rejects_single_blocker`.
//! Local adapter comparisons cover initialization, payment, resolution and artifact
//! departure for both recipients. Unified integration admission remains unverified.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input,
};
use vizier_magic::CardPack;
use vizier_protocol::vizier::test::compliance::v1 as proto;

const BRUISER: &str = include_str!("testdata/embraal-bruiser-probe.mtg");
const CHANGES: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/artifact-condition-menace-changes.mtg"
);
const REJECTION: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/artifact-condition-menace-rejects-single-blocker.mtg"
);

fn pack() -> CardPack {
    let parsed = parse_input(BRUISER, "embraal-bruiser.mtg").unwrap();
    CasePackCompiler::for_named_cards(&[
        "Embraal Bruiser",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Smelt",
        "Urza's Bauble",
        "Wall of Runes",
    ])
    .unwrap()
    .compile_fixture(&parsed)
    .unwrap()
}

fn run(
    pack: &CardPack,
    source: &str,
    path: ExecutionPath,
    category: CaseCategory,
) -> (ExecutedFixture, proto::ComplianceObservation) {
    // Extend the canonical fixture to check a simultaneous opposing instance.
    let source = source.replace(
        "\n}\n\nactions {",
        "\n  card \"Embraal Bruiser\" as $opponent { owner = B; controller = B; zone = battlefield; }\n}\n\nactions {",
    );
    let parsed = parse_input(&source, "embraal-bruiser.mtg").unwrap();
    let input = elaborate_input(parsed, pack).unwrap();
    let mut fixture = build_fixture(&input, pack.clone()).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let result = execute_fixture_with_path(fixture, &input, path).unwrap();
    assert_eq!(result.report.category, category, "{:?}", result.report);
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let committed = if category == CaseCategory::Illegal {
        input.actions.len() - 1
    } else {
        assert!(result.report.replay_checked);
        input.actions.len()
    };
    assert!(
        result.report.outcomes[..committed]
            .iter()
            .all(|outcome| { outcome.result() == proto::ActionResult::Committed }),
        "{:?}",
        result.report
    );
    let observation = observe(&result, &input).unwrap();
    (result, observation)
}

fn has_menace(result: &ExecutedFixture, alias: &str) -> bool {
    let engine = &result.fixture.engine;
    let menace = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Menace")
        .unwrap();
    engine
        .current_characteristics(crate::observe::live_aliases(engine, &result.lineages)[alias])
        .unwrap()
        .keywords
        .contains(&menace)
}

fn assert_menace_scope(result: &ExecutedFixture, active: bool) {
    for alias in ["entrant", "after"] {
        assert_eq!(has_menace(result, alias), active, "{alias}");
    }
    assert!(has_menace(result, "opponent"));
}

fn active_combat(blockers: &str) -> String {
    let source = format!(
        "{}  A attack [$after] at B hold;\n  B block [{blockers}];\n}}\n",
        BRUISER.split_once("  A cast \"Smelt\"").unwrap().0
    );
    if blockers.contains("$second") {
        source.replace("\n}\n\nactions {", "\n  card \"Wall of Runes\" as $second { owner = B; controller = B; zone = battlefield; }\n}\n\nactions {")
    } else {
        source
    }
}

fn prefix(marker: &str) -> String {
    format!("{}}}\n", BRUISER.split_once(marker).unwrap().0)
}

pub(crate) fn embraal_bruiser_tracks_artifact_entry_and_departure() {
    let pack = pack();
    for (marker, active) in [
        ("  A cast $artifact", false),
        ("  A cast \"Smelt\"", true),
        ("  A attack [$after]", false),
    ] {
        let (result, observation) = run(
            &pack,
            &prefix(marker),
            ExecutionPath::Native,
            CaseCategory::Legal,
        );
        assert_menace_scope(&result, active);
        let entrant = observation
            .state
            .unwrap()
            .objects
            .into_iter()
            .find(|object| object.alias == "entrant")
            .unwrap();
        assert!(entrant.tapped, "intrinsic replacement must apply on entry");
    }
    let source = BRUISER.replace("  A attack [$after]", "  checkpoint;\n  A attack [$after]");
    let (result, _) = run(&pack, &source, ExecutionPath::Native, CaseCategory::Legal);
    assert_menace_scope(&result, false);
}

pub(crate) fn embraal_bruiser_rejects_only_the_single_blocker_with_an_artifact() {
    let pack = pack();
    let source = active_combat("$blocker -> $after");
    let (result, _) = run(&pack, &source, ExecutionPath::Native, CaseCategory::Illegal);
    assert_menace_scope(&result, true);
    assert_eq!(
        result.report.outcomes.last().unwrap().result(),
        proto::ActionResult::Rejected
    );
}

fn compare_views(source: &str, expected: u8) {
    let mut session = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = session(
        source.as_bytes(),
        "conditional-menace.mtg",
        ExecutionPath::Native,
    );
    let recipient = session(
        source.as_bytes(),
        "conditional-menace.mtg",
        ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        expected,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        expected,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    if expected == 0 {
        assert_eq!(recipient.output, native.output);
    }
}

pub(crate) fn bruiser_entry_and_artifact_departure_agree_through_player_view() {
    compare_views(BRUISER, 0);
}

pub(crate) fn generic_artifact_condition_departure_agrees_through_player_view() {
    compare_views(CHANGES, 0);
}

pub(crate) fn generic_artifact_condition_rejection_agrees_through_player_view() {
    compare_views(REJECTION, 1);
}

pub(crate) fn bruiser_single_blocker_rejection_agrees_through_player_view() {
    compare_views(&active_combat("$blocker -> $after"), 1);
}

pub(crate) fn bruiser_two_blockers_agree_through_player_view() {
    compare_views(&active_combat("$blocker -> $after, $second -> $after"), 0);
}

pub(crate) fn assigned_intrinsic_entry_replacements_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("sets/TLE/wolf-cove-villager", 0),
        ("sets/SNC/crooked-custodian", 0),
        ("sets/TSP/scarwood-treefolk", 0),
        ("sets/ISD/diregraf-ghoul", 0),
        ("sets/M11/rotting-legion", 0),
        ("sets/ORI/shambling-ghoul", 0),
        ("sets/VOW/unhallowed-phalanx", 0),
    ]);
}
