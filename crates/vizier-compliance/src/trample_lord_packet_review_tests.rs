//! These cards compose existing continuous grants, tap costs, entry decisions,
//! unearth, valiant and vanishing. No new representation is introduced.
//! Recipient support remains unverified without an exact integration report.
use crate::{CaseCategory, CasePackCompiler};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const MUTT: &str = include_str!("../../../compliance/cases/sets/BRO/scrapwork-mutt.mtg");

fn execute(source: &str, count: usize, expected: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Scrapwork Mutt",
            "Nettle Guard",
            "Deep Forest Hermit",
            "Krosan Beast",
            "Urza's Bauble",
            "Implement of Ferocity",
            "Llanowar Behemoth",
            "Grizzly Bears",
            "Dwarven Trader",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let mut parsed = crate::parse_input(source, "trample-lord-review.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let result =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, expected, "{:?}", result.report);
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    if expected == CaseCategory::Legal {
        assert!(result.report.replay_checked);
    } else {
        let (last, preceding) = result.report.outcomes.split_last().unwrap();
        assert_eq!(last.result(), proto::ActionResult::Rejected);
        assert!(preceding.iter().all(|outcome| matches!(
            outcome.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )));
        assert!(
            !matches!(
                result.report.diagnostic.as_deref(),
                Some("no_priority" | "priority_unavailable" | "decision_pending")
            ),
            "{:?}",
            result.report
        );
    }
    crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap()
}

fn run(source: &str, count: usize) -> String {
    execute(source, count, CaseCategory::Legal)
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn mutt_entry_and_unearth_keep_instance_choices_and_departures_separate() {
    facts(
        &run(MUTT, 3),
        &["$draw.zone = A.hand;", "$discard.zone = A.graveyard;"],
    );
    facts(
        &run(MUTT, 5),
        &[
            "$departure.zone = battlefield;",
            "$draw.zone = A.hand;",
            "$draw2.zone = A.library;",
        ],
    );
    facts(&run(MUTT, 6), &["$departure.zone = exile;"]);
    facts(
        &run(MUTT, 9),
        &["$draw.zone = A.graveyard;", "$draw2.zone = A.hand;"],
    );
    facts(
        &run(MUTT, usize::MAX),
        &[
            "$departure.zone = exile;",
            "$haste.zone = exile;",
            "$mutt.zone = battlefield;",
            "B.life = 18;",
        ],
    );
}

#[test]
fn restricted_counter_and_tap_cost_near_misses_reject_the_rule() {
    for source in [
        include_str!(
            "../../../compliance/cases/foundation/packet-activation-boundaries/counter-sorcery-combat.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/packet-activation-boundaries/counter-sorcery-opponent-turn.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/packet-activation-boundaries/tap-creature-opponent.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/packet-activation-boundaries/tap-creature-tapped.mtg"
        ),
    ] {
        execute(source, usize::MAX, CaseCategory::Illegal);
    }
}

pub(crate) fn nettle_bonus_expires_at_cleanup() {
    let source = include_str!("../../../compliance/cases/sets/BLB/nettle-guard.mtg").replace(
        "state {",
        "state { card \"Urza's Bauble\" as $b_draw { owner = B; zone = library; }",
    );
    let source = actions(
        &source,
        "A cast $spell targeting $valiant; A cast \"Giant Growth\" as $second targeting $valiant; A attack [] at B; B attack [] at A hold;",
    );
    facts(
        &run(&source, usize::MAX),
        &[
            "$valiant.power = 3;",
            "$valiant.toughness = 1;",
            "turn.active_player = B;",
        ],
    );
}

pub(crate) fn hermit_vanishing_removes_the_squirrel_bonus_when_the_source_leaves() {
    let source = include_str!("../../../compliance/cases/sets/MH1/deep-forest-hermit.mtg")
        .replace("state {", r#"state {
          zone A.library bottom_to_top { card "Krosan Beast" as $a3; card "Krosan Beast" as $a2; card "Krosan Beast" as $a1; }
          zone B.library bottom_to_top { card "Krosan Beast" as $b3; card "Krosan Beast" as $b2; card "Krosan Beast" as $b1; }
        "#);
    let mut body = "A cast $hermit; A pass priority; B pass priority;".to_owned();
    for _ in 0..3 {
        body.push_str("A attack [] at B; B attack [] at A; B pass priority; A pass priority; B pass priority; A pass priority; A pass priority; B pass priority; A pass priority; B pass priority;");
    }
    facts(
        &run(&actions(&source, &body), usize::MAX),
        &[
            "$hermit.zone = A.graveyard;",
            "$squirrel.power = 1;",
            "$squirrel.toughness = 1;",
            "$created_token_1.power = 1;",
            "$created_token_4.power = 1;",
            "stack.objects = [];",
        ],
    );
}
