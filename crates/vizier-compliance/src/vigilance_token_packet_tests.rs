//! Recipient impact: the assigned cases compose existing Adventure casting,
//! source-entry triggers, defined tokens, entry counters and temporary self effects.
//! Owners: Adventure casting, `compiler_triggers`, `token_creation`, entry counter
//! replacement and the continuous-effect evaluator. No representation changes.
//! Positive proofs are the seven assigned set cases; the tests below add negative
//! exile-permission, payment and readiness proofs and observe trigger resolution.
//! Native evidence only; unified integration recipient admission is unverified.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const ADVENTURE: &str =
    include_str!("../../../compliance/cases/sets/ELD/lonesome-unicorn-rider-in-need.mtg");
const PALADIN: &str = include_str!("testdata/truefire-paladin-selector-original.mtg");
const WATCHDOG: &str = include_str!("../../../compliance/cases/sets/MH3/faithful-watchdog.mtg");
const ENTRANTS: [(&str, &str); 4] = [
    (
        "knight",
        include_str!("../../../compliance/cases/sets/MOM/knight-of-the-new-coalition.mtg"),
    ),
    (
        "parent",
        include_str!("../../../compliance/cases/sets/FDN/prideful-parent.mtg"),
    ),
    (
        "cavalry",
        include_str!("../../../compliance/cases/sets/M19/gallant-cavalry.mtg"),
    ),
    (
        "steed",
        include_str!("../../../compliance/cases/sets/M21/valorous-steed.mtg"),
    ),
];

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, expected: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Lonesome Unicorn // Rider in Need",
            "Truefire Paladin",
            "Faithful Watchdog",
            "Knight of the New Coalition",
            "Prideful Parent",
            "Gallant Cavalry",
            "Valorous Steed",
            "Raccoon Rallier",
            "Island",
            "Plains",
            "Mountain",
            "Forest",
            "Swamp",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "vigilance-token-counterexample.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let result =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{error}\n{source}"));
    assert_eq!(
        result.report.category, expected,
        "{:?}\n{source}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        result.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if expected == CaseCategory::Illegal {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(
            !matches!(
                result.report.diagnostic.as_deref(),
                Some("no_priority" | "priority_unavailable")
            ),
            "{:?}",
            result.report
        );
    } else {
        assert!(result.report.replay_checked);
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

#[test]
fn adventure_exile_permission_is_main_face_only() {
    let cast = "A cast $adventure choosing { mode_group 1 = [mode 2]; };";
    let output = run(&actions(ADVENTURE, cast), CaseCategory::Legal);
    facts(
        &output,
        &[
            "$adventure.zone = exile;",
            "$created_token_1.zone = battlefield;",
            "$created_token_1.power = 2;",
        ],
    );
    let output = run(
        &actions(ADVENTURE, &format!("{cast}\n{cast}")),
        CaseCategory::Illegal,
    );
    facts(&output, &["$adventure.zone = exile;"]);
    assert!(!output.contains("$created_token_2"), "{output}");
    let output = run(
        &actions(
            ADVENTURE,
            "A cast $adventure choosing { mode_group 1 = [mode 1]; };",
        ),
        CaseCategory::Legal,
    );
    facts(
        &output,
        &["$adventure.zone = battlefield;", "$adventure.power = 3;"],
    );
    assert!(!output.contains("$created_token_1"), "{output}");
    let ordinary_exile = ADVENTURE.replace("zone = hand;", "zone = exile;");
    run(
        &actions(&ordinary_exile, "A cast $adventure;"),
        CaseCategory::Illegal,
    );
}

pub(crate) fn paladin_effects_are_self_only_and_require_both_colors_each_time() {
    let body = "A activate $paladin ability printed 2;\nA activate $paladin ability printed 2;\nA activate $paladin ability printed 3;\nA cast @probe as $probe;";
    let output = run(&actions(PALADIN, body), CaseCategory::Legal);
    facts(
        &output,
        &[
            "$paladin.power = 6;",
            "$paladin.toughness = 2;",
            "$paladin.damage = 1;",
            "$other.power = 2;",
            "$other.damage = 0;",
            "$intrinsic.damage = 1;",
        ],
    );
    for mana in ["red: 2, colorless: 2", "white: 2, colorless: 2"] {
        for ability in [2, 3] {
            let source = PALADIN.replace("red: 3, white: 3", mana);
            let output = run(
                &actions(
                    &source,
                    &format!("A activate $paladin ability printed {ability};"),
                ),
                CaseCategory::Illegal,
            );
            facts(&output, &["$paladin.power = 2;"]);
        }
    }
    let body = "A activate $paladin ability printed 2;\nA activate $paladin ability printed 3;\nA activate $paladin ability printed 2;";
    let source = PALADIN.replace("red: 3, white: 3", "red: 2, white: 2");
    let output = run(&actions(&source, body), CaseCategory::Illegal);
    facts(&output, &["$paladin.power = 4;"]);
}

#[test]
fn entry_tokens_wait_for_trigger_resolution_and_vigilance_does_not_grant_haste() {
    for (alias, source) in ENTRANTS {
        let prefix = format!("A cast ${alias} hold;\nA pass priority;\nB pass priority;");
        let output = run(&actions(source, &prefix), CaseCategory::Legal);
        facts(&output, &[&format!("${alias}.zone = battlefield;")]);
        assert!(!output.contains("$created_token_1"), "{output}");
        let output = run(
            &actions(
                source,
                &format!("{prefix}\nA pass priority;\nB pass priority;"),
            ),
            CaseCategory::Legal,
        );
        facts(&output, &["$created_token_1.zone = battlefield;"]);
        assert!(!output.contains("$created_token_2"), "{output}");
    }
    let output = run(
        &actions(WATCHDOG, "A cast $watchdog;\nA attack [$watchdog] at B;"),
        CaseCategory::Illegal,
    );
    facts(
        &output,
        &[
            "$watchdog.counter[\"+1/+1\"] = 3;",
            "$watchdog.power = 3;",
            "$watchdog.tapped = false;",
        ],
    );
}

// Preserve the exact hypothetical keyword-selector regressions separately from
// the printed combat witnesses, which use damage ordering and block legality.
#[test]
fn historic_tower_and_paladin_keyword_selectors_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "tower-defense-selector-original",
            include_bytes!("testdata/tower-defense-selector-original.mtg").as_slice(),
            include_str!("testdata/tower-defense-selector-original.check"),
        ),
        (
            "truefire-paladin-selector-original",
            include_bytes!("testdata/truefire-paladin-selector-original.mtg").as_slice(),
            include_str!("testdata/truefire-paladin-selector-original.check"),
        ),
    ]);
}
