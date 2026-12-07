//! Recipient review: these cards compose the existing combat, entry-counter,
//! source-sacrifice, unearth, CDA and morph owners. No production shape changes.
//! Positive set cases and negative targeting/payment/timing counterexamples below
//! exercise native replay and both recipients through the `PlayerView` adapter,
//! including issued actions and wire round trips at casting, turn-up, trigger,
//! departure and resolution boundaries. Unified integration admission remains
//! unverified; these tests certify only this checkout.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const WAR: &str = include_str!("../../../compliance/cases/sets/ALL/balduvian-war-makers.mtg");
const SPRINTER: &str = include_str!("../../../compliance/cases/sets/RIX/storm-fleet-sprinter.mtg");
const GROUND: &str = include_str!("../../../compliance/cases/sets/PLC/groundbreaker.mtg");
const SERPENT: &str = include_str!("../../../compliance/cases/sets/CSP/lightning-serpent.mtg");
const SPARK: &str = include_str!("../../../compliance/cases/sets/CON/hellspark-elemental.mtg");
const ELDER: &str = include_str!("testdata/m12-dungrove-elder-original.mtg");
const BOGLE: &str = include_str!("../../../compliance/cases/sets/EVE/slippery-bogle.mtg");
const MAULER: &str = include_str!("../../../compliance/cases/sets/KTK/sagu-mauler.mtg");
const PATHS: [ExecutionPath; 2] = [ExecutionPath::Native, ExecutionPath::PlayerView];

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Balduvian War-Makers",
            "Frost Giant",
            "Horrible Hordes",
            "Kraken Hatchling",
            "Storm Fleet Sprinter",
            "Groundbreaker",
            "Lightning Serpent",
            "Hellspark Elemental",
            "Dungrove Elder",
            "Slippery Bogle",
            "Dwarven Trader",
            "Murder",
            "Unsummon",
            "Prodigal Sorcerer",
            "Sagu Mauler",
            "Forest",
            "Mountain",
            "Island",
            "Swamp",
            "Plains",
        ])
        .unwrap()
    })
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool, path: ExecutionPath) -> ExecutedFixture {
    let parsed = parse_input(source, "haste-hexproof-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
        .unwrap_or_else(|error| panic!("{path:?}: {error:?}\n{source}"));
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{path:?}: {:?}\n{source}",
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
    }
    result
}

fn reject(source: &str, path: ExecutionPath) {
    let parsed = parse_input(source, "negative-packet.mtg").unwrap();
    let count = parsed.actions.len();
    if count > 1 {
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let mut prefix = parsed.clone();
        prefix.actions.pop();
        let input = elaborate_input(prefix, &pack).unwrap();
        let result =
            execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path).unwrap();
        assert_eq!(
            result.report.category,
            CaseCategory::Legal,
            "{:?}",
            result.report
        );
        assert_eq!(result.report.outcomes.len(), count - 1);
        assert!(result.report.replay_checked);
    }
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path) {
        Ok(result) => {
            assert_eq!(
                result.report.category,
                CaseCategory::Illegal,
                "{:?}",
                result.report
            );
            assert_eq!(result.report.outcomes.len(), count);
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        }
        Err(error) => {
            assert_eq!(path, ExecutionPath::PlayerView);
            assert_eq!(
                error.kind(),
                crate::ComplianceErrorKind::RecipientRejected,
                "{error:?}"
            );
        }
    }
}

fn facts(result: &ExecutedFixture, expected: &[&str]) {
    let aliases = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    for expected in expected {
        let (alias, stats) = expected.split_once(':').unwrap();
        let (power, toughness) = stats.split_once('/').unwrap();
        let current = result
            .fixture
            .engine
            .current_characteristics(aliases[alias])
            .unwrap();
        assert_eq!(
            current.power.map(vizier_core::CheckedI64::get),
            Some(power.parse().unwrap())
        );
        assert_eq!(
            current.toughness.map(vizier_core::CheckedI64::get),
            Some(toughness.parse().unwrap())
        );
    }
}

fn observation(source: &str, path: ExecutionPath) -> String {
    let parsed = parse_input(source, "observed-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = run(source, true, path);
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn contains(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn canonical_combat_cases_and_rejected_block_reach_intended_boundary() {
    for path in PATHS {
        contains(
            &observation(WAR, path),
            &[
                "$war_makers.power = 4;",
                "$war_makers.toughness = 4;",
                "$small_blocker.zone = B.graveyard;",
                "$large_blocker.zone = B.graveyard;",
            ],
        );
        contains(
            &observation(GROUND, path),
            &["$groundbreaker.zone = A.graveyard;", "B.life = 15;"],
        );
        reject(SPRINTER, path);
        let unblocked = SPRINTER.replace(
            "B block [$blocker -> $sprinter];",
            "B block []; A pass priority; B pass priority;",
        );
        contains(&observation(&unblocked, path), &["B.life = 18;"]);
    }
}

pub(crate) fn canonical_morph_and_forest_cases_run_through_both_recipients() {
    for path in PATHS {
        contains(
            &observation(MAULER, path),
            &[
                "$hidden.face_down = true;",
                "$hidden.power = 2;",
                "$hidden.toughness = 2;",
                "$subject.face_down = false;",
                "$subject.power = 6;",
                "$subject.toughness = 6;",
                "$attacker.zone = battlefield;",
                "$vulnerable.zone = A.graveyard;",
                "B.life = 15;",
            ],
        );
        contains(
            &observation(ELDER, path),
            &[
                "$elder.power = 2;",
                "$elder.toughness = 2;",
                "$friendly_elder.zone = B.graveyard;",
            ],
        );
        reject(BOGLE, path);
    }
}

pub(crate) fn canonical_variable_counter_and_unearth_combat_cases_run_through_both_recipients() {
    for path in PATHS {
        contains(
            &observation(SERPENT, path),
            &["$serpent.zone = A.graveyard;", "B.life = 17;"],
        );
        contains(
            &observation(SPARK, path),
            &["$elemental.zone = exile;", "B.life = 18;"],
        );
    }
}

pub(crate) fn rampage_ignores_first_blocker_and_expires() {
    for path in PATHS {
        let setup = "A cast $war_makers; A attack [$war_makers] at B hold;";
        let single = actions(
            WAR,
            &format!(
                "{setup} B block [$small_blocker -> $war_makers]; A pass priority; B pass priority;"
            ),
        );
        facts(&run(&single, true, path), &["war_makers:3/3"]);
        let double = actions(
            WAR,
            &format!(
                "{setup} B block [$small_blocker -> $war_makers, $large_blocker -> $war_makers]; A pass priority; B pass priority;"
            ),
        );
        facts(&run(&double, true, path), &["war_makers:4/4"]);
        let expiry = WAR.trim_end().strip_suffix('}').unwrap().to_owned()
            + " A pass priority; B pass priority; }";
        facts(&run(&expiry, true, path), &["war_makers:3/3"]);
    }
}

pub(crate) fn lightning_serpent_has_power_only_counters_including_zero_x() {
    for path in PATHS {
        for x in [0, 2] {
            let source = actions(
                SERPENT,
                &format!("A cast $serpent choosing {{ variable x = {x}; }};"),
            );
            let result = run(&source, true, path);
            facts(&result, &[&format!("serpent:{}/1", 2 + x)]);
            if x == 2 {
                contains(
                    &observation(&source, path),
                    &["$serpent.counter[\"+1/+0\"] = 2;"],
                );
            }
        }
    }
}

pub(crate) fn hellspark_normal_end_step_and_unearth_end_step_and_bounce() {
    for path in PATHS {
        let normal = SPARK
            .replace("zone = A.graveyard;", "zone = hand;")
            .replace(
                "A activate $elemental ability printed 3;",
                "A cast $elemental;",
            );
        let ending = normal.trim_end().strip_suffix('}').unwrap().to_owned()
            + " A pass priority; B pass priority; }";
        contains(
            &observation(&ending, path),
            &["$elemental.zone = A.graveyard;", "B.life = 18;"],
        );
        let returned = ending
            .replace("zone = hand;", "zone = A.graveyard;")
            .replace(
                "A cast $elemental;",
                "A activate $elemental ability printed 3;",
            );
        contains(&observation(&returned, path), &["$elemental.zone = exile;"]);
        // With no combat damage, distinguish the two end-step triggers from
        // the earlier zone-change replacement and order them while both exist.
        let normal_end = actions(
            &SPARK.replace("zone = A.graveyard;", "zone = hand;"),
            "A cast $elemental; A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;",
        );
        contains(
            &observation(&normal_end, path),
            &["$elemental.zone = A.graveyard;"],
        );
        let unearth_end = actions(
            SPARK,
            "A activate $elemental ability printed 3; A attack [] at B; A pass priority; B pass priority; A choose for $elemental choice 0 = ordered [1, 2]; A pass priority; B pass priority; A pass priority; B pass priority;",
        );
        contains(
            &observation(&unearth_end, path),
            &["$elemental.zone = exile;"],
        );
        let bounce = SPARK.replace("red: 1", "red: 1, blue: 1");
        let bounce = actions(
            &bounce,
            "A activate $elemental ability printed 3; A cast \"Unsummon\" as $bounce targeting $elemental;",
        );
        contains(&observation(&bounce, path), &["$elemental.zone = exile;"]);
    }
}

pub(crate) fn unearth_rejects_wrong_color_wrong_zone_and_instant_timing() {
    for path in PATHS {
        let activate = "A activate $elemental ability printed 3;";
        reject(
            &actions(&SPARK.replace("red: 1", "blue: 1"), activate),
            path,
        );
        reject(
            &actions(
                &SPARK.replace("zone = A.graveyard;", "zone = battlefield;"),
                activate,
            ),
            path,
        );
        reject(
            &actions(
                &SPARK.replace(
                    "phase = precombat_main; step = none;",
                    "phase = ending; step = end;",
                ),
                activate,
            ),
            path,
        );
    }
}

pub(crate) fn hexproof_allows_own_targets_and_refuses_opposing_spells_and_abilities() {
    for path in PATHS {
        let friendly = actions(
            &BOGLE
                .replace("active = B", "active = A")
                .replace("mana B =", "mana A =")
                .replace(
                    "holder = B; started_with = B",
                    "holder = A; started_with = A",
                ),
            "A cast \"Murder\" as $spell targeting $bogle;",
        );
        contains(
            &observation(&friendly, path),
            &["$bogle.zone = A.graveyard;"],
        );
        reject(
            &ELDER.replace("targeting $friendly_elder", "targeting $elder"),
            path,
        );
        reject(
            &MAULER.replace("targeting $vulnerable", "targeting $attacker"),
            path,
        );
        contains(
            &observation(ELDER, path),
            &["$friendly_elder.zone = B.graveyard;"],
        );
        let friendly_mauler = actions(
            &MAULER.replace(
                "colorless: 12, green: 1, blue: 1",
                "colorless: 12, green: 1, blue: 1, black: 2",
            ),
            "A activate $subject ability printed 2; A activate $subject ability printed 2; A cast \"Bilbo's Deadly Slice\" as $removal targeting $subject;",
        );
        contains(
            &observation(&friendly_mauler, path),
            &["$subject.zone = A.graveyard;"],
        );
        let ability = BOGLE.replace(
            "state {",
            "state { card \"Prodigal Sorcerer\" as $source { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }",
        );
        reject(
            &actions(
                &ability,
                "B activate $source ability printed 1 targeting $bogle;",
            ),
            path,
        );
        let no_hexproof = ability.replace(
            "card \"Slippery Bogle\" as $bogle",
            "card \"Dwarven Trader\" as $bogle",
        );
        contains(
            &observation(
                &actions(
                    &no_hexproof,
                    "B activate $source ability printed 1 targeting $bogle;",
                ),
                path,
            ),
            &["$bogle.zone = A.graveyard;"],
        );
    }
}

pub(crate) fn morph_requires_exact_cost_and_turns_up_at_instant_speed() {
    for path in PATHS {
        let wrong = MAULER.replace(
            "colorless: 12, green: 1, blue: 1",
            "colorless: 12, green: 2",
        );
        reject(
            &actions(
                &wrong,
                "A activate $subject ability printed 2; A activate $subject ability printed 2;",
            ),
            path,
        );
        let underpaid = MAULER.replace("colorless: 12, green: 1, blue: 1", "colorless: 2");
        reject(
            &actions(&underpaid, "A activate $subject ability printed 2;"),
            path,
        );
        let instant = actions(
            &MAULER.replace("state {", "definitions { card @pending { name = \"Generic Pending Spell\"; types = [instant]; abilities { spell draw_cards 1; } } } state {"),
            "A activate $subject ability printed 2; A cast @pending as $pending targeting A hold; A activate $subject ability printed 2;",
        );
        facts(&run(&instant, true, path), &["subject:6/6"]);
    }
}

pub(crate) fn elder_counts_controlled_forests_dynamically_in_all_zones() {
    for path in PATHS {
        let source = ELDER.replace("definitions {", "definitions { card @land_removal { name = \"Generic Forest Removal\"; types = [instant]; abilities { spell destroy_target card_type land; } }").replace("owner = A; controller = A; zone = battlefield; }\n  card @forest as $opponent_forest", "owner = B; controller = A; zone = battlefield; }\n  card @forest as $opponent_forest").replace("state {", "state { card \"Dungrove Elder\" as $hand_elder { owner = A; zone = hand; } card \"Dungrove Elder\" as $grave_elder { owner = A; zone = graveyard; }");
        let source = actions(
            &source,
            "B cast @land_removal as $removal targeting $first_forest;",
        );
        facts(
            &run(&source, true, path),
            &["elder:1/1", "hand_elder:1/1", "grave_elder:1/1"],
        );
    }
}

pub(crate) fn source_sacrifice_and_variable_power_counter_foundations_cover_both_recipients() {
    const END: &str = include_str!("testdata/end-step-sacrifice-source-original.mtg");
    const COUNTERS: &str =
        include_str!("testdata/variable-entry-plus-one-plus-zero-counters-original.mtg");
    for path in PATHS {
        contains(
            &observation(END, path),
            &[
                "$subject.zone = A.graveyard;",
                "$friendly.zone = battlefield;",
                "$opposing.zone = battlefield;",
            ],
        );
        contains(
            &observation(COUNTERS, path),
            &[
                "$hydra.power = 5;",
                "$hydra.toughness = 1;",
                "$hydra.counter[\"+1/+0\"] = 3;",
            ],
        );
    }
}

pub(crate) fn rampage_scales_and_keeps_simultaneous_instances_independent() {
    let source = include_str!(
        "../../../compliance/cases/foundation/03-combat/rampage-counts-blockers-beyond-first.mtg"
    );
    for path in PATHS {
        facts(
            &run(source, true, path),
            &["subject:4/4", "witness:6/6", "unblocked:2/2"],
        );
    }
}
