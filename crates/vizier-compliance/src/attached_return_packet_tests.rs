//! Review proof for death returns and delayed Aura attachment. The typed owners
//! are `attached_creature_return`, `return_with_counter`, `delayed_aura_return`
//! and `return_target_and_auras`; the four paired foundation cases are included
//! below. New action/capture composition is native-tested, including intermediate
//! boundaries, replay and paired recipient execution. Product admission is
//! unverified on the unified
//! integration checkout; this proof does not claim recipient certification.
use crate::{CaseCategory, CasePackCompiler};

const GIFT: &str = include_str!("testdata/attached-creature-delayed-aura-return-probe.mtg");
const MARK: &str = include_str!("testdata/attached-upkeep-return-all-auras-probe.mtg");

fn run(source: &str, count: usize, facts: &[&str]) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap()
    });
    let mut parsed = crate::parse_input(source, "attached-return-review.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}\n{source}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    assert!(executed.report.replay_checked);
    let output = crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
    for fact in facts {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
    output
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

pub(crate) fn gift_returns_only_at_the_end_step_and_attaches_again() {
    run(
        GIFT,
        1,
        &["$host.zone = battlefield;", "$gift.zone = battlefield;"],
    );
    run(
        GIFT,
        2,
        &[
            "$host.zone = battlefield;",
            "$host.controller = B;",
            "$gift.zone = A.graveyard;",
        ],
    );
    run(
        GIFT,
        usize::MAX,
        &[
            "$gift.zone = battlefield;",
            "$host.zone = battlefield;",
            "stack.objects = [];",
        ],
    );
}

pub(crate) fn mark_waits_for_its_controllers_upkeep() {
    // End of its controller's turn and the opponent's turn are still too early.
    for count in [2, 7, 11] {
        run(
            MARK,
            count,
            &[
                "$host.zone = battlefield;",
                "$mark.zone = battlefield;",
                "$extra.zone = battlefield;",
            ],
        );
    }
}

pub(crate) fn death_returns_do_not_trigger_on_exile_or_another_creature() {
    let vigor = include_str!("testdata/attached-creature-return-hand-review.mtg");
    let indenture = include_str!("testdata/attached-creature-return-entry-counter-review.mtg");
    run(
        &actions(
            vigor,
            "A cast @subject as $aura targeting $host; A cast @destroy as $kill targeting $bonus_host;",
        ),
        usize::MAX,
        &[
            "$host.zone = battlefield;",
            "$aura.zone = battlefield;",
            "$bonus_host.zone = A.graveyard;",
            "stack.objects = [];",
        ],
    );
    for (source, cast) in [
        (vigor, "A cast @subject as $aura targeting $host;"),
        (indenture, "A cast @subject as $aura targeting $host;"),
    ] {
        let source = source.replace("Destroy target creature.", "Exile target creature.");
        run(
            &actions(
                &source,
                &format!("{cast} A cast @destroy as $kill targeting $host;"),
            ),
            usize::MAX,
            &[
                "$host.zone = exile;",
                "$aura.zone = A.graveyard;",
                "stack.objects = [];",
            ],
        );
    }
}

macro_rules! proof {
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

pub(crate) fn return_foundations_agree_through_both_recipients() {
    paired(&[
        proof!("attached-creature-return-hand"),
        proof!("attached-creature-return-entry-counter"),
        proof!("attached-creature-delayed-aura-return"),
        proof!("attached-upkeep-return-all-auras"),
    ]);
}

pub(crate) fn return_counterexamples_agree_through_both_recipients() {
    paired(&[
        proof!("delayed-aura-refuses-departed-host"),
        proof!("delayed-aura-refuses-departed-source"),
        proof!("attached-creature-return-refuses-departed-card"),
        proof!("attached-upkeep-return-after-source-departure"),
    ]);
}

fn paired(cases: &[(&str, &str)]) {
    let sources = cases
        .iter()
        .map(|(source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, check) in cases {
        let mut outputs = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source.as_bytes(), "attached-return-recipient-review", path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, 0, "{path:?}: {output}");
            for fact in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}: {output}"
                );
            }
            outputs.push(output);
        }
        assert_eq!(outputs[0], outputs[1]);
    }
}
