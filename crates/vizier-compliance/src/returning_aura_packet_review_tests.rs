//! Counterexamples complement the canonical set pairs using their parsed Oracle cards.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, parse_input,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const ASPECT: &str = include_str!("../../../compliance/cases/sets/TSP/aspect-of-mongoose.mtg");
const ALGAE: &str = include_str!("../../../compliance/cases/sets/USG/spreading-algae.mtg");
const PIRATES: &str = include_str!("../../../compliance/cases/sets/XLN/prosperous-pirates.mtg");

fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Aspect of Mongoose",
            "Spreading Algae",
            "Prosperous Pirates",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "returning-aura-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}",
        result.report
    );
    let (last, prior) = result.report.outcomes.split_last().unwrap();
    assert!(
        prior.iter().all(|outcome| matches!(
            outcome.result(),
            ActionResult::Committed | ActionResult::Suspended
        )),
        "{:?}",
        result.report
    );
    assert_eq!(
        last.result(),
        if legal {
            ActionResult::Committed
        } else {
            ActionResult::Rejected
        },
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    }
    result
}

fn append(source: &str, action: &str) -> String {
    format!(
        "{}\n{action}\n}}\n",
        source.trim_end().strip_suffix('}').unwrap()
    )
}

pub(crate) fn aspect_grants_shroud_to_either_players_creature_and_returns() {
    let result = run(ASPECT, true);
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let shroud = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Shroud")
        .unwrap();
    assert!(
        engine
            .current_characteristics(aliases["other"])
            .unwrap()
            .keywords
            .contains(&shroud)
    );
    assert!(
        !engine
            .current_characteristics(aliases["creature"])
            .unwrap()
            .keywords
            .contains(&shroud)
    );
    run(
        &append(ASPECT, "A cast \"Pacifism\" as $rejected targeting $other;"),
        false,
    );
    let own_host = ASPECT.replace("owner = B; controller = B;", "owner = A; controller = A;");
    run(
        &append(
            &own_host,
            "A cast \"Pacifism\" as $rejected targeting $other;",
        ),
        false,
    );
}

pub(crate) fn spreading_algae_rejects_non_swamp_even_after_return() {
    run(ALGAE, true);
    run(&append(ALGAE, "A cast $algae targeting $forest;"), false);
}

pub(crate) fn prosperous_pirates_makes_exactly_two_single_use_treasures() {
    run(PIRATES, true);
    run(&append(PIRATES, r#"A cast "Flying Men" as $third;"#), false);
    let too_expensive =
        PIRATES.replace(r#"A cast "Firebolt" as"#, r#"A cast "Volcanic Hammer" as"#);
    run(&too_expensive, false);
}
