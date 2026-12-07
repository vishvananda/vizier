//! Native counterexamples for the threshold and granted-activation compositions.
//! Existing compiler activation/threshold owners, continuous-effect programs,
//! regeneration and source-graveyard triggers supply all representations.
//! Recipient admission remains unverified on this base.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const INITIATE: &str = source!("MH2/cabal-initiate");
const CENTAUR: &str = source!("ODY/crashing-centaur");
const IDEAL: &str = source!("TSP/fallen-ideal");
const GRIMACE: &str = include_str!("testdata/skeletal-grimace-activation-review.mtg");
const TROLLHIDE: &str = include_str!("testdata/trollhide-activation-review.mtg");
const SILHOUETTE: &str = include_str!("testdata/savage-silhouette-activation-review.mtg");
const SNAKESKIN: &str = include_str!("testdata/molting-snakeskin-activation-review.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool) -> (ExecutedFixture, String) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Cabal Initiate",
            "Crashing Centaur",
            "Fallen Ideal",
            "Burning Anger",
            "Skeletal Grimace",
            "Trollhide",
            "Savage Silhouette",
            "Molting Snakeskin",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "threshold-aura-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let accepted = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..accepted]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                ActionResult::Committed | ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if !legal {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            ActionResult::Rejected
        );
        assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
    }
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    result.fixture.objects = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    (result, output)
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, expected: bool) {
    let engine = &result.fixture.engine;
    let keyword = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let current = engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(
        current.keywords.contains(&keyword),
        expected,
        "{alias}: {name}"
    );
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn postcombat(source: &str) -> String {
    let source = source
        .replace(
            "state {",
            "state {\n  card \"Forest\" as $next_draw { owner = B; zone = library; }",
        )
        .replace("phase = precombat_main", "phase = postcombat_main");
    if source.contains("turn {") {
        source
    } else {
        source.replace("state {", "state {\n  turn { number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }")
    }
}

pub(crate) fn threshold_keywords_and_temporary_grants_have_distinct_durations() {
    for (source, temporary, threshold, base_stats, full_stats) in [
        (
            INITIATE,
            "Lifelink",
            None,
            ["$source.power = 2;", "$source.toughness = 1;"],
            ["$source.power = 3;", "$source.toughness = 3;"],
        ),
        (
            CENTAUR,
            "Trample",
            Some("Shroud"),
            ["$source.power = 3;", "$source.toughness = 4;"],
            ["$source.power = 5;", "$source.toughness = 6;"],
        ),
    ] {
        let source = postcombat(source);
        let (before, output) = run(&actions(&source, "A pass priority;"), true);
        facts(&output, &base_stats);
        keyword(&before, "source", temporary, false);
        if let Some(name) = threshold {
            keyword(&before, "source", name, false);
        }
        let activation = "A activate $source ability printed 1 hold creating $grant choosing { discard = $discard; }; A pass priority; B pass priority;";
        let (after, output) = run(&actions(&source, activation), true);
        facts(&output, &full_stats);
        facts(&output, &["$discard.zone = A.graveyard;"]);
        keyword(&after, "source", temporary, true);
        if let Some(name) = threshold {
            keyword(&after, "source", name, true);
        }
        let (expired, output) = run(
            &actions(
                &source,
                &format!(
                    "{activation} A pass priority; B pass priority; A pass priority; B pass priority;"
                ),
            ),
            true,
        );
        facts(&output, &full_stats);
        facts(&output, &["turn.number = 3;", "turn.active_player = B;"]);
        keyword(&expired, "source", temporary, false);
        if let Some(name) = threshold {
            keyword(&expired, "source", name, true);
        }
    }
}

pub(crate) fn fallen_ideal_stacks_pumps_and_keeps_only_flying_after_cleanup() {
    let source = postcombat(IDEAL);
    let body = "A cast $aura targeting $creature; A activate $creature ability printed 1 hold creating $pump choosing { sacrifice = $sacrifice; }; A pass priority; B pass priority; A activate $creature ability printed 1 hold creating $second choosing { sacrifice = $trigger_host; }; A pass priority; B pass priority;";
    let (pumped, output) = run(&actions(&source, body), true);
    facts(
        &output,
        &[
            "$creature.power = 6;",
            "$creature.toughness = 4;",
            "$sacrifice.zone = A.graveyard;",
            "$trigger_host.zone = A.graveyard;",
        ],
    );
    keyword(&pumped, "creature", "Flying", true);
    let (expired, output) = run(
        &actions(
            &source,
            &format!("{body} A pass priority; B pass priority; A pass priority; B pass priority;"),
        ),
        true,
    );
    facts(
        &output,
        &[
            "$creature.power = 2;",
            "$creature.toughness = 2;",
            "turn.number = 3;",
            "turn.active_player = B;",
        ],
    );
    keyword(&expired, "creature", "Flying", true);
}

pub(crate) fn regeneration_grants_require_the_printed_color_and_disappear_with_the_aura() {
    for (source, from, to) in [
        (GRIMACE, "colorless: 1, black: 2", "colorless: 2, black: 1"),
        (
            TROLLHIDE,
            "colorless: 3, green: 2",
            "colorless: 4, green: 1",
        ),
        (
            SILHOUETTE,
            "colorless: 3, green: 2",
            "colorless: 4, green: 1",
        ),
        (
            SNAKESKIN,
            "colorless: 2, black: 2",
            "colorless: 3, black: 1",
        ),
    ] {
        let activation =
            "A cast $aura targeting $creature; A activate $creature ability printed 1;";
        let (_, output) = run(&actions(&source.replace(from, to), activation), false);
        facts(
            &output,
            &[
                "$aura.zone = battlefield;",
                "$creature.tapped = false;",
                "$creature.damage = 1;",
            ],
        );
        let (_, output) = run(&actions(source, activation), true);
        facts(
            &output,
            &["$creature.tapped = false;", "$creature.damage = 1;"],
        );
        let bounce = source.replace(
            "Destroy target creature.",
            "Return target permanent to its owner's hand.",
        );
        let (_, output) = run(
            &actions(
                &bounce,
                "A cast $aura targeting $creature; A cast @destroy as $bounce targeting $aura; A activate $creature ability printed 1;",
            ),
            false,
        );
        facts(
            &output,
            &[
                "$aura.zone = A.hand;",
                "$creature.power = 2;",
                "$creature.toughness = 2;",
            ],
        );
    }
}
