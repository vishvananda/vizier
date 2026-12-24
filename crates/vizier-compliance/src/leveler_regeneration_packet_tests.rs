//! Recipient impact: these eight cards compose existing level-band, counter,
//! activation, mana, regeneration, prevention, discard and suspend shapes.
//! The compiler's `compiler_leveler` owner supplies band and sorcery contracts;
//! existing engine continuous effects, targeting, combat and replacement owners
//! supply their behavior. No production or serialized shape changes.
//! Positive assigned leveler, Ith and Hollow set cases pair with
//! `foundation.leveler.reject_ability_below_band`,
//! `foundation.leveler.reject_end_step`, `foundation.leveler.reject_opponent_turn`,
//! `foundation.effects.shroud_friendly_spell`, `foundation.effects.shroud_opponent_spell`,
//! `foundation.effects.regeneration_shield_expires` and
//! `foundation.effects.regeneration_shields_are_one_shot`.
//! Tests inspect initial bands, resolved activations, choices and cleanup.
//! Native evidence only: recipient admission remains unverified pending an
//! exact source-bound report from the unified integration checkout.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const ASSASSIN: &str = source!("ROE/guul-draz-assassin");
const CRYPTOLOGIST: &str = source!("ROE/enclave-cryptologist");
const MAGE: &str = source!("ROE/brimstone-mage");
const VINDICATOR: &str = source!("ROE/kabira-vindicator");
const CHAMPION: &str = source!("ROE/null-champion");
const HADA: &str = source!("ROE/hada-spy-patrol");
const ITH: &str = source!("TSP/ith-high-arcanist");
const HOLLOW: &str = source!("UDS/yavimaya-hollow");

fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Guul Draz Assassin",
            "Enclave Cryptologist",
            "Brimstone Mage",
            "Kabira Vindicator",
            "Null Champion",
            "Hada Spy Patrol",
            "Ith, High Arcanist",
            "Yavimaya Hollow",
            "Lightning Bolt",
            "Murder",
            "Fortress Crab",
            "Balduvian Bears",
            "Ornithopter",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "leveler-regeneration-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error}\n{source}"));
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
    let committed = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..committed]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
    }
    result.fixture.objects = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    result
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(source: &str, expected: &[&str]) {
    let result = run(source, true);
    let parsed = parse_input(source, "packet.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn stats(result: &ExecutedFixture, alias: &str, expected: (i64, i64)) {
    let current = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        expected
    );
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, expected: bool) {
    let engine = &result.fixture.engine;
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    let current = engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    assert_eq!(current.keywords.contains(&id), expected);
}

pub(crate) fn level_bands_and_sorcery_timing() {
    for (source, name, base, lower, upper, first, last) in [
        (ASSASSIN, "Guul Draz Assassin", (1, 1), (2, 2), (4, 4), 2, 3),
        (
            CRYPTOLOGIST,
            "Enclave Cryptologist",
            (0, 1),
            (0, 1),
            (0, 1),
            1,
            2,
        ),
        (MAGE, "Brimstone Mage", (2, 2), (2, 3), (2, 4), 1, 2),
        (
            VINDICATOR,
            "Kabira Vindicator",
            (2, 4),
            (3, 6),
            (4, 8),
            2,
            4,
        ),
        (CHAMPION, "Null Champion", (1, 1), (4, 2), (7, 3), 1, 3),
        (HADA, "Hada Spy Patrol", (1, 1), (2, 2), (3, 3), 1, 2),
    ] {
        for level in [0, first - 1, first, last, last + 1, 12] {
            let isolated = format!(
                "compliance = 3; id = \"test.level-band\"; case = \"Exact card band\"; rules = \"mcr-2026-08-07\"; oracle = \"oracle-2026-08-22\"; defaults = isolated_action_v3; tags = []; covers = []; state {{ card \"{name}\" as $subject {{ owner = A; controller = A; zone = battlefield; counters = {{\"level\": {level}}}; }} }} actions {{ A pass priority; }}"
            );
            let isolated = isolated.replace("counters = {\"level\": 0};", "counters = {};");
            let result = run(&isolated, true);
            stats(
                &result,
                "subject",
                if level < first {
                    base
                } else if level <= last {
                    lower
                } else {
                    upper
                },
            );
            if name == "Hada Spy Patrol" {
                keyword(&result, "subject", "Shroud", level > last);
            }
        }
        let alias = if name == "Hada Spy Patrol" {
            "spy"
        } else if name == "Kabira Vindicator" {
            "upper"
        } else {
            "lower"
        };
        for timing in [
            "turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }",
            "turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; } priority { holder = A; started_with = B; passed = [B]; }",
        ] {
            let late = source.replace("state {", &format!("state {{ {timing}"));
            run(
                &actions(&late, &format!("A activate ${alias} ability printed 1;")),
                false,
            );
        }
        run(
            &actions(
                source,
                &format!(
                    "A cast \"Ornithopter\" as $pending hold; A activate ${alias} ability printed 1;"
                ),
            ),
            false,
        );
    }
    for (source, alias, ability) in [
        (ASSASSIN, "lower", 7),
        (CRYPTOLOGIST, "lower", 7),
        (MAGE, "lower", 7),
        (CHAMPION, "lower", 6),
    ] {
        let target = if source == ASSASSIN || source == MAGE {
            " targeting $lower_target"
        } else {
            ""
        };
        run(
            &actions(
                source,
                &format!("A activate ${alias} ability printed {ability}{target};"),
            ),
            false,
        );
    }
}

pub(crate) fn hada_shroud_and_unblockability_follow_bands() {
    run(HADA, false);
    let setup = HADA.replace(
        "state {",
        "state { mana B = { black: 2, colorless: 1 }; card \"Fortress Crab\" as $blocker { owner = B; controller = B; zone = battlefield; counters = {\"+0/+1\": 2}; }",
    );
    for level in [0, 1, 2, 3, 12] {
        let source = setup
            .replace(
                "counters = {\"level\": 2}",
                &format!("counters = {{\"level\": {level}}}"),
            )
            .replace("counters = {\"level\": 0};", "counters = {};");
        let targeted = actions(&source, "A cast $spell targeting $spy;");
        run(&targeted, level < 3);
        let opponent = actions(
            &source,
            "A pass priority; B cast \"Murder\" as $probe targeting $spy;",
        );
        run(&opponent, level < 3);
        run(
            &actions(
                &source,
                "A attack [$spy] at B hold; B block [$blocker -> $spy];",
            ),
            level == 0,
        );
    }
    let transitioned = actions(
        &setup,
        "A activate $spy ability printed 1; A attack [$spy] at B hold; B block [];",
    );
    facts(
        &transitioned,
        &[
            "$spy.counter[\"level\"] = 3;",
            "$spy.power = 3;",
            "$spy.toughness = 3;",
            "B.life = 17;",
        ],
    );
    let result = run(&actions(&setup, "A activate $spy ability printed 1;"), true);
    keyword(&result, "spy", "Shroud", true);
    stats(&result, "spy", (3, 3));
}

pub(crate) fn assassin_modifiers_expire_and_mage_targets_players() {
    let expiry = actions(
        ASSASSIN,
        "A activate $lower ability printed 1; A activate $upper ability printed 1; A activate $lower ability printed 4 targeting $lower_target; A activate $upper ability printed 7 targeting $upper_target; checkpoint; A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;",
    );
    facts(
        &expiry,
        &[
            "$lower_target.power = 3;",
            "$lower_target.toughness = 3;",
            "$upper_target.power = 5;",
            "$upper_target.toughness = 5;",
            "turn.number = 2;",
        ],
    );
    facts(
        &actions(
            MAGE,
            "A activate $lower ability printed 1; A activate $upper ability printed 1; A activate $lower ability printed 4 targeting B; A activate $upper ability printed 7 targeting A;",
        ),
        &["B.life = 19;", "A.life = 17;"],
    );
    run(
        &actions(
            MAGE,
            "A activate $lower ability printed 4 targeting B; A activate $lower ability printed 4 targeting B;",
        ),
        false,
    );
    let insufficient = ASSASSIN
        .replace("black: 4", "black: 0")
        .replace("counters = {\"level\": 1}", "counters = {\"level\": 2}");
    run(
        &actions(
            &insufficient,
            "A activate $lower ability printed 4 targeting $lower_target;",
        ),
        false,
    );
    let sick = MAGE.replace(
        "as $lower { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; counters = {\"level\": 1}; }",
        "as $lower { owner = A; zone = A.hand; }",
    );
    run(
        &actions(
            &sick,
            "A cast $lower; A activate $lower ability printed 1; A activate $lower ability printed 4 targeting B;",
        ),
        false,
    );
}

pub(crate) fn regeneration_costs_and_one_shot_shields() {
    let upper = CHAMPION
        .replace("counters = {\"level\": 3}", "counters = {\"level\": 4}")
        .replace("colorless: 4, black: 3", "colorless: 3, black: 8");
    let repeated = actions(
        &upper,
        "A activate $upper ability printed 6; A activate $upper ability printed 6; A cast $destroy targeting $upper; A choose for $upper choice 0 = 1; A cast \"Murder\" as $second targeting $upper;",
    );
    facts(
        &repeated,
        &[
            "$upper.zone = battlefield;",
            "$upper.tapped = true;",
            "$upper.damage = 0;",
        ],
    );
    let consumed = actions(
        &upper,
        "A activate $upper ability printed 6; A activate $upper ability printed 6; A cast $destroy targeting $upper; A choose for $upper choice 0 = 1; A cast \"Murder\" as $second targeting $upper; A cast \"Murder\" as $third targeting $upper;",
    );
    facts(&consumed, &["$upper.zone = A.graveyard;"]);
    run(
        &actions(
            &upper.replace("black: 8", "black: 0"),
            "A activate $upper ability printed 6;",
        ),
        false,
    );
    run(
        &actions(
            HOLLOW,
            "A activate $forest ability printed 1; A activate $hollow ability printed 1; A activate $hollow ability printed 2 targeting $creature;",
        ),
        false,
    );
    run(
        &actions(
            &HOLLOW.replace("card \"Forest\" as $forest", "card \"Plains\" as $forest"),
            "A activate $hollow ability printed 2 targeting $creature;",
        ),
        false,
    );
    run(
        &actions(
            HOLLOW,
            "A activate $forest ability printed 1; A activate $hollow ability printed 2 targeting $hollow;",
        ),
        false,
    );
    let no_destroy = actions(
        HOLLOW,
        "A activate $forest ability printed 1; A activate $hollow ability printed 2 targeting $creature;",
    );
    facts(
        &no_destroy,
        &[
            "$creature.zone = battlefield;",
            "$creature.damage = 1;",
            "$creature.tapped = false;",
        ],
    );
}

pub(crate) fn ith_requires_an_attacker_and_preserves_noncombat_damage() {
    run(
        &actions(
            ITH,
            "A activate $ith ability printed 2 targeting $attacker;",
        ),
        false,
    );
    let mana = ITH.replace(
        "mana A = {",
        "card \"Mountain\" as $mountain { owner = A; controller = A; zone = battlefield; }\n  mana A = {",
    );
    let damage = actions(
        &mana,
        "A attack [$ith, $attacker] at B hold; A activate $ith ability printed 2 targeting $ith; A cast \"Lightning Bolt\" as $bolt targeting $ith;",
    );
    let result = run(&damage, true);
    keyword(&result, "ith", "Vigilance", true);
    facts(
        &damage,
        &[
            "$ith.zone = battlefield;",
            "$ith.tapped = false;",
            "$ith.damage = 3;",
        ],
    );
    let tapped = ITH.replace(
        "as $ith { owner = A; controller = A; zone = battlefield;",
        "as $ith { owner = A; controller = A; zone = battlefield; tapped = true;",
    );
    run(
        &actions(
            &tapped,
            "A attack [$attacker] at B hold; A activate $ith ability printed 2 targeting $attacker;",
        ),
        false,
    );
    for cost in ["white: 0, blue: 1", "white: 1, blue: 0"] {
        run(
            &actions(
                &ITH.replace("white: 1, blue: 1", cost),
                "A activate $suspended ability printed 3;",
            ),
            false,
        );
    }
}
