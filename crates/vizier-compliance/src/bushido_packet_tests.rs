//! Counterexamples instantiate the canonical catalog cards from their set cases.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, parse_input,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const BATTLE_MAD: &str = include_str!("../../../compliance/cases/sets/CHK/battle-mad-ronin.mtg");
const CURSED: &str = include_str!("../../../compliance/cases/sets/CHK/cursed-ronin.mtg");
const JADE: &str = include_str!("testdata/sets-MH2-jade-avenger-mutation.mtg");

#[test]
fn independent_bushido_abilities_agree_on_both_paths() {
    crate::commander_foundation_tests::run_using(
        &CasePackCompiler::new().expect("published Oracle cards"),
        include_str!("testdata/bushido-independent-instances-original.mtg"),
        include_str!("testdata/bushido-independent-instances-original.check"),
    );
}

fn with_actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").expect("canonical actions").0;
    format!("{header}actions {{ {actions} }}")
}

fn run(compiler: &CasePackCompiler, source: &str, expected: CaseCategory) -> ExecutedFixture {
    let parsed = parse_input(source, "bushido-packet.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("compile");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");
    assert_eq!(
        executed.report.category, expected,
        "{:?}\n{source}",
        executed.report
    );
    // An illegal final action must not conceal a rejected setup or earlier payment.
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let prior = executed.report.outcomes.len() - 1;
    assert!(
        executed.report.outcomes[..prior]
            .iter()
            .all(|outcome| outcome.result() == ActionResult::Committed)
    );
    assert_eq!(
        executed.report.outcomes[prior].result(),
        if expected == CaseCategory::Legal {
            assert!(executed.report.replay_checked);
            ActionResult::Committed
        } else {
            ActionResult::Rejected
        }
    );
    executed
}

fn assert_stats(executed: &ExecutedFixture, alias: &str, power: i64, toughness: i64) {
    let aliases = crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages);
    let current = executed
        .fixture
        .engine
        .current_characteristics(aliases[alias])
        .expect("current characteristics");
    assert_eq!(current.power.map(vizier_core::CheckedI64::get), Some(power));
    assert_eq!(
        current.toughness.map(vizier_core::CheckedI64::get),
        Some(toughness)
    );
}

pub(crate) fn battle_mad_ronin_requires_attack_only_when_able() {
    let compiler = CasePackCompiler::for_named_cards(&["Battle-Mad Ronin", "Mountain"]).unwrap();
    let omission = with_actions(BATTLE_MAD, "A attack [] at B hold;");
    run(&compiler, &omission, CaseCategory::Illegal);
    let tapped = omission.replace("controlled_since = before_current_turn;", "tapped = true;");
    let executed = run(&compiler, &tapped, CaseCategory::Legal);
    assert_stats(&executed, "ronin", 1, 1);
    // Cast this turn to test actual summoning sickness, rather than infer fixture timestamps.
    let hand = BATTLE_MAD
        .replace(
            "zone = battlefield; controlled_since = before_current_turn;",
            "zone = hand;",
        )
        .replace("state {", "state { mana A = { red: 2 };");
    let newly_cast = with_actions(&hand, "A cast $ronin; A attack [] at B hold;");
    let executed = run(&compiler, &newly_cast, CaseCategory::Legal);
    assert_stats(&executed, "ronin", 1, 1);
    let premature = newly_cast.replace("A attack []", "A attack [$ronin]");
    run(&compiler, &premature, CaseCategory::Illegal);
}

pub(crate) fn cursed_ronin_repeated_pumps_require_black_and_expire() {
    let compiler = CasePackCompiler::for_named_cards(&["Cursed Ronin", "Swamp", "Plains"]).unwrap();
    let twice = with_actions(
        &CURSED.replace("black: 1", "black: 2"),
        "A activate $ronin ability printed 2; A activate $ronin ability printed 2;",
    );
    let executed = run(&compiler, &twice, CaseCategory::Legal);
    assert_stats(&executed, "ronin", 3, 3);
    let third = twice.trim_end().strip_suffix('}').unwrap().to_owned()
        + " A activate $ronin ability printed 2; }";
    let executed = run(&compiler, &third, CaseCategory::Illegal);
    assert_stats(&executed, "ronin", 3, 3);
    let wrong_color = with_actions(
        &CURSED.replace("black: 1", "white: 1"),
        "A activate $ronin ability printed 2;",
    );
    let executed = run(&compiler, &wrong_color, CaseCategory::Illegal);
    assert_stats(&executed, "ronin", 1, 1);
    let ending = twice.replace(
        "phase = precombat_main; step = none;",
        "phase = ending; step = end;",
    );
    let expired = ending.trim_end().strip_suffix('}').unwrap().to_owned()
        + " checkpoint; A pass priority; B pass priority; }";
    let executed = run(&compiler, &expired, CaseCategory::Legal);
    assert_stats(&executed, "ronin", 1, 1);
}

pub(crate) fn jade_avenger_bushido_triggers_once_and_only_for_the_blocked_instance() {
    let compiler =
        CasePackCompiler::for_named_cards(&["Jade Avenger", "Axebane Beast", "Forest"]).unwrap();
    let source = JADE.replace(
        "state {",
        "state {\n card \"Axebane Beast\" as $second { owner = B; controller = B; zone = battlefield; }\n card \"Jade Avenger\" as $unblocked { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }",
    );
    let source = with_actions(
        &source,
        "A attack [$avenger, $unblocked] at B hold;\n B block [$blocker -> $avenger, $second -> $avenger];\n A pass priority; B pass priority;",
    );
    let executed = run(&compiler, &source, CaseCategory::Legal);
    assert_stats(&executed, "avenger", 4, 4);
    assert_stats(&executed, "unblocked", 2, 2);
}
