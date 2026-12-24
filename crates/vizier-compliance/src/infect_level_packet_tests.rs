//! Recipient impact: this packet composes existing level-band, infect, scry,
//! proliferate, self-pump, mana and combat-restriction shapes. Compiler owners
//! `compiler_leveler`, `compiler_proliferate` and ordinary activated/static
//! parsing feed the existing engine keyword, combat, counter, library and
//! continuous-effect owners. No production representation changes.
//! Positive and negative foundation IDs are recorded in each support shard.
//! These tests inspect timing, issued actions, choices and resolution with
//! canonical Oracle cards. Native evidence only: `PlayerView` admission is
//! unverified pending an exact source-bound unified integration report.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, parse_input,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const JUGGERNAUT: &str =
    include_str!("../../../compliance/cases/sets/MBS/phyrexian-juggernaut.mtg");
const AGENT: &str = include_str!("../../../compliance/cases/sets/NPH/blighted-agent.mtg");
const MASTER: &str = include_str!("../../../compliance/cases/sets/ROE/transcendent-master.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Phyrexian Juggernaut",
            "Blighted Agent",
            "Transcendent Master",
            "Murder",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str) -> ExecutedFixture {
    let parsed = parse_input(source, "infect-level-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error}\n{source}"))
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn rejected(source: &str, diagnostic: &str) {
    let result = run(source);
    assert_eq!(
        result.report.category,
        CaseCategory::Illegal,
        "{:?}",
        result.report
    );
    assert_eq!(result.report.diagnostic.as_deref(), Some(diagnostic));
    let input = parse_input(source, "negative-packet.mtg").unwrap();
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let (last, setup) = result.report.outcomes.split_last().unwrap();
    assert_eq!(last.result(), ActionResult::Rejected);
    assert!(setup.iter().all(|outcome| matches!(
        outcome.result(),
        ActionResult::Committed | ActionResult::Suspended
    )));
}

pub(crate) fn juggernaut_requires_ready_attacker_but_not_newly_cast_or_tapped() {
    let result = run(JUGGERNAUT);
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    rejected(
        &JUGGERNAUT.replace("attack [$juggernaut]", "attack []"),
        "illegal_attacker",
    );
}

pub(crate) fn blighted_agent_rejects_an_explicit_block() {
    let source = AGENT.replace(
        "A attack [$agent] at B;",
        "A attack [$agent] at B hold;\n  B block [$blocker -> $agent];",
    );
    rejected(&source, "illegal_blocker");
}

pub(crate) fn master_bands_lifelink_and_indestructible() {
    let result = run(MASTER);
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    let input = parse_input(MASTER, "master.mtg").unwrap();
    let input = elaborate_input(input, result.fixture.engine.card_pack()).unwrap();
    let output = crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
    for fact in include_str!("../../../compliance/cases/sets/ROE/transcendent-master.check")
        .lines()
        .filter(|line| !line.is_empty())
    {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn master_rejects_non_sorcery_timing() {
    let end_step = MASTER.replace(
        "phase = precombat_main; step = none;",
        "phase = ending; step = end;",
    );
    rejected(
        &actions(&end_step, "A activate $master6 ability printed 1;"),
        "sorcery_timing",
    );
    let other_turn = MASTER.replace("active = A;", "active = B;");
    rejected(
        &actions(&other_turn, "A activate $master6 ability printed 1;"),
        "sorcery_timing",
    );
    rejected(
        &actions(
            MASTER,
            "A activate $master6 ability printed 1 hold;\nA activate $master12 ability printed 1;",
        ),
        "sorcery_timing",
    );
}
