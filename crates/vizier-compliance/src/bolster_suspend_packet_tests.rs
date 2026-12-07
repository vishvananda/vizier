//! These cards compose supported bolster, combat, suspend, Aura and search shapes.
//! Owners are `compiler_bolster`, `compiler_suspend`, `compiler_static`'s attached
//! characteristics, `game::suspend`, `delayed_free_cast` and `resolution_evaluation`.
//! The set fixtures test entry/death choices and each suspend upkeep/cast boundary.
//! Foundation positive/negative probes cover least toughness, nonbasic search,
//! creature-only enchant and artifact-or-land targeting. Both recipients are
//! exercised locally; unified integration recipient admission remains unverified.

use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! case {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Sandsteppe Scavenger",
            "Sandcrafter Mage",
            "Abzan Skycaptain",
            "Aven Tactician",
            "Sandsteppe Mastodon",
            "Plunder",
            "Petrified Plating",
            "Search for Tomorrow",
            "Forest",
            "Island",
            "Mountain",
            "Plains",
            "Swamp",
        ])
        .expect("canonical Oracle sources")
    })
}

fn run(source: &str, path: ExecutionPath) -> String {
    let parsed = parse_input(source, "bolster-suspend-packet.mtg").expect("parse");
    let pack = compiler().compile_fixture(&parsed).expect("compile Oracle");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("build");
    let result = execute_fixture_with_path(fixture, &input, path)
        .unwrap_or_else(|error| panic!("{path:?}: {error:?}"));
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{path:?}: {:?}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    assert!(
        result.report.outcomes.iter().all(|outcome| matches!(
            outcome.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )),
        "{path:?}: {:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    serialize_observation(&observe(&result, &input).expect("observe")).expect("facts")
}

fn verify(source: &str, expected: &str) {
    let native = run(source, ExecutionPath::Native);
    assert_eq!(native, run(source, ExecutionPath::PlayerView));
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        assert!(
            native.lines().any(|line| line == fact),
            "missing {fact}:\n{native}"
        );
    }
}

macro_rules! verify_case {
    ($path:literal) => {
        verify(
            case!($path),
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        )
    };
}

pub(crate) fn scavenger_entry_agrees_with_recipient() {
    verify_case!("DTK/sandsteppe-scavenger");
}
pub(crate) fn mage_entry_agrees_with_recipient() {
    verify_case!("DTK/sandcrafter-mage");
}
pub(crate) fn skycaptain_death_agrees_with_recipient() {
    verify_case!("FRF/abzan-skycaptain");
}
pub(crate) fn tactician_entry_agrees_with_recipient() {
    verify_case!("DTK/aven-tactician");
}
pub(crate) fn mastodon_entry_agrees_with_recipient() {
    verify_case!("FRF/sandsteppe-mastodon");
}
pub(crate) fn plunder_suspend_agrees_with_recipient() {
    verify_case!("TSP/plunder");
    let source = case!("TSP/plunder")
        .replace("mana A = { red: 7 };", "mana A = { red: 1, green: 1 };")
        .replace("  A cast $subject targeting $artifact;\n", "");
    // Two available mana cannot pay the printed five-mana cost at any upkeep.
    verify(
        &source,
        "legal;\n$artifact.zone = battlefield;\n$land.zone = B.graveyard;\n$suspended.zone = A.graveyard;\n$subject.zone = A.hand;\nstack.objects = [];",
    );
    let header = source.split_once("actions {").unwrap().0;
    let suspension = format!("{header}actions {{ A activate $suspended ability printed 2; }}");
    verify(
        &suspension,
        "legal;\n$suspended.zone = exile;\n$suspended.counter[\"time\"] = 4;\nstack.objects = [];",
    );
    refuse(&suspension.replace("red: 1, green: 1", "green: 2"));
    refuse(&suspension.replace("red: 1, green: 1", "red: 1"));
}
pub(crate) fn plating_suspend_agrees_with_recipient() {
    verify_case!("FUT/petrified-plating");
    let header = case!("FUT/petrified-plating")
        .split_once("actions {")
        .unwrap()
        .0;
    let suspension = format!("{header}actions {{ A activate $subject ability printed 3; }}");
    verify(
        &suspension,
        "legal;\n$subject.zone = exile;\n$subject.counter[\"time\"] = 2;\nstack.objects = [];",
    );
    refuse(&suspension.replace("mana A = { green: 1 };", "mana A = { red: 1 };"));
}
pub(crate) fn search_suspend_agrees_with_recipient() {
    verify_case!("TSP/search-for-tomorrow");
    let header = case!("TSP/search-for-tomorrow")
        .split_once("actions {")
        .unwrap()
        .0;
    let suspension = format!("{header}actions {{ A activate $subject ability printed 2; }}");
    verify(
        &suspension,
        "legal;\n$subject.zone = exile;\n$subject.counter[\"time\"] = 2;\nstack.objects = [];",
    );
    refuse(&suspension.replace("mana A = { green: 1 };", "mana A = { red: 1 };"));
}

fn decline(source: &str, alias: &str, expected: &str) {
    let marker = format!("  A choose for ${alias} choice 0 = ${alias};");
    let prefix = source
        .split_once(&marker)
        .expect("last-counter cast choice")
        .0;
    verify(
        &format!("{prefix}  A choose for ${alias} choice 0 = [];\n}}\n"),
        expected,
    );
}

pub(crate) fn suspend_declines_agree_with_recipient() {
    decline(
        case!("TSP/plunder"),
        "suspended",
        "legal;\n$suspended.zone = exile;\n$artifact.zone = B.graveyard;\n$land.zone = battlefield;\nstack.objects = [];",
    );
    decline(
        case!("FUT/petrified-plating"),
        "subject",
        "legal;\n$subject.zone = exile;\n$host.power = 1;\n$host.toughness = 1;\nstack.objects = [];",
    );
    decline(
        case!("TSP/search-for-tomorrow"),
        "subject",
        "legal;\n$subject.zone = exile;\n$forest.zone = A.library;\nA.library.identity_epoch = 0;\nstack.objects = [];",
    );
}

pub(crate) fn positive_and_negative_foundations_agree_with_recipient() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/destroy-artifact-or-land", 0),
        (
            "foundation/05-effects/destroy-artifact-or-land-rejects-creature",
            1,
        ),
        ("foundation/02-casting/enchant-creature-pump", 0),
        (
            "foundation/02-casting/enchant-creature-pump-rejects-artifact",
            1,
        ),
        ("foundation/05-effects/search-basic-land-put-battlefield", 0),
        (
            "foundation/05-effects/search-basic-land-put-battlefield-rejects-nonbasic",
            0,
        ),
        ("foundation/05-effects/bolster-dies-controller", 0),
    ]);
}

fn refuse(source: &str) {
    let mut execute = crate::adapter::fixture_session_for_sources(&[source.as_bytes()])
        .expect("payment probe compiler");
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute(source.as_bytes(), "suspend-payment.mtg", path);
        assert_eq!(
            result.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}
