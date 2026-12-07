//! Counterexamples reuse the exact catalog cards and canonical set fixtures.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const CLERIC: &str =
    include_str!("../../../compliance/cases/sets/ZNR/skyclave-cleric-skyclave-basilica.mtg");
const RHOX: &str = include_str!("../../../compliance/cases/sets/CON/rhox-bodyguard.mtg");
const FRACTAL: &str = include_str!("../../../compliance/cases/sets/SOS/pterafractyl.mtg");
const HOUND: &str = include_str!("testdata/affa-guard-hound-pump-original.mtg");
const RAGER: &str = include_str!("../../../compliance/cases/sets/TSP/bogardan-rager.mtg");
const ALPHA: &str = include_str!("testdata/briarpack-alpha-pump-original.mtg");
const SOLDIER: &str =
    include_str!("../../../compliance/cases/sets/LTR/soldier-of-the-grey-host.mtg");

#[test]
fn adamant_applies_spending_threshold_to_charge_counters() {
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/adamant-entry-two-charge.mtg"),
        include_str!("testdata/adamant-entry-two-charge.check"),
    );
}

#[test]
fn ravenous_uses_x_with_independent_entry_counters() {
    let compiler = CasePackCompiler::for_named_cards(&["Breath of Life", "Urza's Bauble"]).unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/ravenous-extra-counters-original.mtg"),
            include_str!("testdata/ravenous-extra-counters-original.check"),
        ),
        (
            include_str!("testdata/ravenous-uncast-entry-original.mtg"),
            include_str!("testdata/ravenous-uncast-entry-original.check"),
        ),
    ] {
        crate::commander_foundation_tests::run_using(&compiler, source, expected);
    }
}

#[test]
fn earthbend_zero_returns_a_land_that_dies_immediately() {
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/earthbend-zero-original.mtg"),
        include_str!("testdata/earthbend-zero-original.check"),
    );
}

fn session() -> impl FnMut(&str, CaseCategory) -> String {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Skyclave Cleric // Skyclave Basilica",
        "Twiddle",
        "Bandage",
        "Urza's Bauble",
        "Rhox Bodyguard",
        "Balduvian Bears",
        "Pterafractyl",
        "Affa Guard Hound",
        "Bogardan Rager",
        "Briarpack Alpha",
        "Soldier of the Grey Host",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, expected| {
        let parsed = parse_input(source, "entry-creature-counterexample.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut fixture = build_fixture(&input, pack).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let executed = execute_fixture(fixture, &input).unwrap();
        assert_eq!(executed.report.category, expected, "{:?}", executed.report);
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            executed.report
        );
        let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            executed.report.outcomes[..preceding].iter().all(|outcome| {
                matches!(
                    outcome.result(),
                    vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                        | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
                )
            }),
            "{:?}",
            executed.report
        );
        if expected == CaseCategory::Illegal {
            return String::new();
        }
        assert!(executed.report.replay_checked);
        let observation =
            observe(&executed, &input).unwrap_or_else(|error| panic!("{error}: {source}"));
        serialize_observation(&observation).unwrap()
    }
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn append(source: &str, actions: &str) -> String {
    format!(
        "{}\n{actions}\n}}\n",
        source.trim_end().strip_suffix('}').unwrap()
    )
}

fn entry_pumps_target_self_and_expire(run: &mut impl FnMut(&str, CaseCategory) -> String) {
    for (source, power, toughness) in [(HOUND, 0, 3), (RAGER, 4, 0), (ALPHA, 2, 2), (SOLDIER, 2, 0)]
    {
        let ending = source.replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        );
        let boosted = run(&ending, CaseCategory::Legal);
        facts(
            &boosted,
            &[
                &format!("$target.power = {};", 2 + power),
                &format!("$target.toughness = {};", 20 + toughness),
                "$entry.zone = battlefield;",
            ],
        );
        let expired = run(
            &append(
                &ending,
                "  checkpoint;\n  B pass priority;\n  A pass priority;\n  assert_replay;",
            ),
            CaseCategory::Legal,
        );
        facts(
            &expired,
            &[
                "$target.power = 2;",
                "$target.toughness = 20;",
                "turn.number = 3;",
                "turn.active_player = A;",
            ],
        );
        let self_target = source.replace("choice 0 = $target", "choice 0 = $entry");
        let (base_power, base_toughness) = if source == RAGER {
            (3, 4)
        } else if source == ALPHA {
            (3, 3)
        } else {
            (2, 2)
        };
        facts(
            &run(&self_target, CaseCategory::Legal),
            &[
                &format!("$entry.power = {};", base_power + power),
                &format!("$entry.toughness = {};", base_toughness + toughness),
                "$target.power = 2;",
                "$target.toughness = 20;",
            ],
        );
        // Stop at the invalid target choice so a later priority rejection cannot satisfy this test.
        let target = source
            .lines()
            .find(|line| line.contains(" as $target {"))
            .expect("entry pump target declaration");
        let invalid = source.replacen(
            target,
            "  card \"Urza's Bauble\" as $target { owner = B; controller = B; zone = battlefield; }",
            1,
        );
        let invalid = format!(
            "{}\n}}\n",
            invalid
                .split_once("  B pass priority;\n  A pass priority;")
                .unwrap()
                .0
        );
        run(&invalid, CaseCategory::Illegal);
    }
}

fn exalted_requires_one_attacker_and_expires(run: &mut impl FnMut(&str, CaseCategory) -> String) {
    let expired = append(
        RHOX,
        "  A pass priority;\n  B pass priority;\n  B pass priority;\n  assert_replay;",
    );
    facts(
        &run(&expired, CaseCategory::Legal),
        &[
            "$attacker.power = 2;",
            "$attacker.toughness = 2;",
            "B.life = 17;",
            "A.life = 23;",
            "turn.active_player = B;",
        ],
    );
    let two = RHOX.replace("state {", "state {\n  card \"Balduvian Bears\" as $second { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }")
        .replace("A attack [$attacker]", "A attack [$attacker, $second]");
    facts(
        &run(&two, CaseCategory::Legal),
        &[
            "$attacker.power = 2;",
            "$attacker.toughness = 2;",
            "$second.power = 2;",
            "$second.toughness = 2;",
            "A.life = 23;",
        ],
    );
    let ready = RHOX.replace(
        "zone = hand;",
        "zone = battlefield; controlled_since = before_current_turn;",
    );
    let setup = ready.split_once("actions {").unwrap().0;
    let alone = format!(
        "{setup}actions {{\n  A attack [$entry] at B;\n  A pass priority;\n  B pass priority;\n}}\n"
    );
    facts(
        &run(&alone, CaseCategory::Legal),
        &[
            "$entry.power = 3;",
            "$entry.toughness = 4;",
            "$attacker.power = 2;",
            "A.life = 20;",
        ],
    );
}

fn basilica_entry_and_variable_counters_have_boundary_evidence(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    let entry = format!(
        "{}\n}}\n",
        CLERIC.split_once("  A cast $untap_spell").unwrap().0
    );
    facts(
        &run(&entry, CaseCategory::Legal),
        &[
            "$land.tapped = true;",
            "$land.name = \"Skyclave Basilica\";",
            "$land.card_types = [\"Land\"];",
            "A.life = 22;",
        ],
    );
    // Before untapping, its printed mana ability cannot be paid.
    run(
        &append(&entry, "  A activate $land ability printed 2;"),
        CaseCategory::Illegal,
    );
    facts(
        &run(CLERIC, CaseCategory::Legal),
        &[
            "$white_spell.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
            "A.life = 22;",
        ],
    );
    let zero = FRACTAL
        .replace("variable x = 3", "variable x = 0")
        .replace("green: 4, blue: 1", "green: 1, blue: 1");
    facts(
        &run(&zero, CaseCategory::Legal),
        &["$entry.zone = A.graveyard;", "A.life = 22;"],
    );
    let one = FRACTAL
        .replace("variable x = 3", "variable x = 1")
        .replace("green: 4, blue: 1", "green: 2, blue: 1");
    facts(
        &run(&one, CaseCategory::Legal),
        &[
            "$entry.counter[\"+1/+1\"] = 1;",
            "$entry.power = 2;",
            "$entry.toughness = 1;",
            "A.life = 22;",
        ],
    );
}

fn printed_flying_rejects_ground_blocks(run: &mut impl FnMut(&str, CaseCategory) -> String) {
    for (source, name) in [
        (FRACTAL, "Pterafractyl"),
        (SOLDIER, "Soldier of the Grey Host"),
    ] {
        let setup = source.split_once("state {").unwrap().0;
        let source = format!(
            "{setup}state {{\n  card \"{name}\" as $flyer {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; counters = {{\"+1/+1\": 1}}; }}\n  card \"Rhox Bodyguard\" as $blocker {{ owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }}\n}}\nactions {{\n  A attack [$flyer] at B hold;\n  B block [$blocker -> $flyer];\n}}\n"
        );
        run(&source, CaseCategory::Illegal);
    }
}

pub(crate) fn assert_entry_creature_contract() {
    crate::execute::assert_bounded_target_list_contract();
    let mut run = session();
    entry_pumps_target_self_and_expire(&mut run);
    exalted_requires_one_attacker_and_expires(&mut run);
    basilica_entry_and_variable_counters_have_boundary_evidence(&mut run);
    printed_flying_rejects_ground_blocks(&mut run);
}

#[test]
fn untargeted_damage_excludes_shroud_across_cleanup() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Aerie Mystics",
        "Crimson Kobolds",
        "Urza's Bauble",
        "Armored Warhorse",
        "Bilbo's Deadly Slice",
    ])
    .unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/aerie-mystics-without-shroud-original.mtg"),
        include_str!("testdata/aerie-mystics-without-shroud-original.check"),
    );
}
