//! Counterexamples execute the assigned catalog cards through the Oracle compiler.
//! These compose existing shapes; recipient admission remains unverified on this lane.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const LAND: &str = include_str!("testdata/fut-keldon-megaliths-original.mtg");
const DRAGON: &str = include_str!("testdata/rakdos-pit-dragon-hellbent-original.mtg");
const ENFORCERS: &str = include_str!("../../../compliance/cases/sets/MSH/kingpin-s-enforcers.mtg");
const GIANT: &str = include_str!("../../../compliance/cases/sets/WOE/grabby-giant-that-s-mine.mtg");
const MONK: &str = include_str!("../../../compliance/cases/sets/TOR/militant-monk.mtg");
const ADMIRER: &str = include_str!("../../../compliance/cases/sets/WOE/toadstool-admirer.mtg");
const KNIGHT: &str = include_str!("../../../compliance/cases/sets/EOE/knight-luminary.mtg");
const WATER: &str = include_str!("../../../compliance/cases/sets/TLE/ruthless-waterbender.mtg");

fn run(source: &str, actions: &str, category: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Keldon Megaliths",
            "Rakdos Pit Dragon",
            "Kingpin's Enforcers",
            "Grabby Giant // That's Mine",
            "Flying Men",
            "Mizzium Skin",
            "Militant Monk",
            "Toadstool Admirer",
            "Shape the Sands",
            "Knight Luminary",
            "Ruthless Waterbender",
            "Lightning Bolt",
            "Plains",
            "Forest",
            "Mountain",
            "Island",
            "Swamp",
        ])
        .unwrap()
    });
    let source = format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    );
    let parsed = parse_input(&source, "hellbent-activation-counterexample.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category, category,
        "{actions}: {:?}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    if category == CaseCategory::Illegal {
        assert!(
            result.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| outcome.result() == proto::ActionResult::Committed),
            "{:?}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    } else {
        assert!(result.report.replay_checked);
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(output.lines().any(|line| line == *fact), "{fact}: {output}");
    }
}

fn ending(source: &str) -> String {
    source
        .replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        )
        .replace(
            "state {",
            "state {\n card \"Plains\" as $next_draw { owner = B; zone = B.library; }",
        )
}

pub(crate) fn megaliths_requires_empty_hand_and_pays_tap_and_red() {
    let source = LAND.replace(
        "mana A = { colorless: 1 };",
        "mana A = { colorless: 1, red: 1 };",
    );
    let setup = "A play $played; A cast $payment;";
    run(
        &source,
        "A play $played; A activate $damage ability printed 3 targeting B;",
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &source,
            &format!("{setup} A activate $damage ability printed 3 targeting B;"),
            CaseCategory::Legal,
        ),
        &["B.life = 19;", "$damage.tapped = true;"],
    );
    let empty = source.replace(
        "  card @red_spell as $payment { owner = A; zone = A.hand; }",
        "",
    );
    run(
        &empty,
        "A play $played; A activate $played ability printed 3 targeting B;",
        CaseCategory::Illegal,
    );
    run(
        &empty,
        "A play $played; A activate $damage ability printed 3 targeting B; A activate $damage ability printed 3 targeting B;",
        CaseCategory::Illegal,
    );
    let wrong_mana = empty.replace("colorless: 1, red: 1", "colorless: 2");
    // Other lands are tapped so autotap cannot supply the missing red.
    let wrong_mana = wrong_mana.replace("tapped = false", "tapped = true")
        .replace("as $damage { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; tapped = true", "as $damage { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; tapped = false");
    run(
        &wrong_mana,
        "A play $played; A activate $damage ability printed 3 targeting B;",
        CaseCategory::Illegal,
    );
}

pub(crate) fn megaliths_any_target_and_refill_after_activation() {
    let source = LAND
        .replace("  card @red_spell as $payment { owner = A; zone = A.hand; }", "")
        .replace("mana A = { colorless: 1 };", "mana A = { colorless: 1, red: 1 };")
        .replace("definitions {", "definitions {\n card @body { name = \"Generic Damage Target\"; types = [creature]; power = 2; toughness = 3; }\n card @walker { name = \"Generic Damage Planeswalker\"; types = [planeswalker]; loyalty = 5; }\n card @draw { name = \"Generic Activation Hand Refill\"; types = [artifact]; oracle_text = \"{T}: Draw a card.\"; }")
        .replace("state {", "state {\n card @draw as $refill { owner = A; controller = A; zone = battlefield; }\n card @body as $body { owner = B; controller = B; zone = battlefield; }\n card @walker as $walker { owner = B; controller = B; zone = battlefield; }\n card @red_spell as $drawn { owner = A; zone = A.library; }");
    for (target, fact) in [
        ("A", "A.life = 19;"),
        ("B", "B.life = 19;"),
        ("$body", "$body.damage = 1;"),
        ("$walker", "$walker.counter[\"loyalty\"] = 4;"),
    ] {
        facts(
            &run(
                &source,
                &format!(
                    "A play $played; A activate $damage ability printed 3 targeting {target};"
                ),
                CaseCategory::Legal,
            ),
            &[fact],
        );
    }
    run(
        &source,
        "A play $played; A activate $damage ability printed 3 targeting $mana;",
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &source,
            "A play $played; A activate $damage ability printed 3 targeting B hold; A activate $refill ability printed 1; A pass priority; B pass priority;",
            CaseCategory::Legal,
        ),
        &["B.life = 19;", "$drawn.zone = A.hand;"],
    );
}

pub(crate) fn dragon_hellbent_changes_and_temporary_grants_expire() {
    let held = DRAGON.replace(
        "state {",
        "state {\n card @flying_probe as $held { owner = A; zone = A.hand; }",
    );
    facts(
        &run(&held, "A attack [$dragon] at B;", CaseCategory::Legal),
        &["B.life = 17;"],
    );
    facts(
        &run(
            &held,
            "A activate $dragon ability printed 1; A cast $held targeting $dragon; A attack [$dragon] at B;",
            CaseCategory::Legal,
        ),
        &["B.life = 14;"],
    );
    let refill = DRAGON.replace("definitions {", "definitions {\n card @draw { name = \"Generic Hand Refill\"; types = [artifact]; oracle_text = \"{T}: Draw a card.\"; }")
        .replace("state {", "state {\n card @draw as $draw { owner = A; controller = A; zone = battlefield; }\n card @flying_probe as $drawn { owner = A; zone = library; }");
    facts(
        &run(
            &refill,
            "A activate $draw ability printed 1; A attack [$dragon] at B;",
            CaseCategory::Legal,
        ),
        &["B.life = 17;", "$drawn.zone = A.hand;"],
    );
    let source = ending(DRAGON).replace("red: 3", "red: 4");
    let pump = "A activate $dragon ability printed 1; A activate $dragon ability printed 2; A activate $dragon ability printed 2;";
    facts(
        &run(&source, pump, CaseCategory::Legal),
        &["$dragon.power = 5;", "$dragon.toughness = 3;"],
    );
    facts(
        &run(
            &source,
            &format!("{pump} A pass priority; B pass priority;"),
            CaseCategory::Legal,
        ),
        &[
            "$dragon.power = 3;",
            "$dragon.toughness = 3;",
            "turn.number = 4;",
        ],
    );
    run(
        &source,
        &format!(
            "{pump} A pass priority; B pass priority; B cast @flying_probe as $probe targeting $dragon;"
        ),
        CaseCategory::Illegal,
    );
    run(
        DRAGON,
        "A cast @flying_probe as $probe targeting $dragon;",
        CaseCategory::Illegal,
    );
}

pub(crate) fn enforcers_sacrifices_self_and_rejects_foreign_or_wrong_costs() {
    facts(
        &run(
            ENFORCERS,
            "A activate $enforcers ability printed 2 choosing { sacrifice = $enforcers; };",
            CaseCategory::Legal,
        ),
        &[
            "$enforcers.zone = A.graveyard;",
            "$second_drawn.zone = A.hand;",
            "$first_drawn.zone = A.library;",
        ],
    );
    let foreign = ENFORCERS.replace(
        "card \"Urza's Bauble\" as $artifact { owner = A; controller = A",
        "card \"Urza's Bauble\" as $artifact { owner = B; controller = B",
    );
    run(
        &foreign,
        "A activate $enforcers ability printed 2 choosing { sacrifice = $artifact; };",
        CaseCategory::Illegal,
    );
    let land = ENFORCERS.replace(
        "card \"Urza's Bauble\" as $artifact",
        "card \"Plains\" as $artifact",
    );
    run(
        &land,
        "A activate $enforcers ability printed 2 choosing { sacrifice = $artifact; };",
        CaseCategory::Illegal,
    );
    let wrong_mana = ENFORCERS.replace(
        "card \"Swamp\" as $a_swamp_",
        "card \"Wastes\" as $a_swamp_",
    );
    assert_ne!(wrong_mana, ENFORCERS);
    run(
        &wrong_mana,
        "A activate $enforcers ability printed 2 choosing { sacrifice = $creature; };",
        CaseCategory::Illegal,
    );
    let held = "A activate $enforcers ability printed 2 hold choosing { sacrifice = $artifact; };";
    facts(
        &run(ENFORCERS, held, CaseCategory::Legal),
        &[
            "$artifact.zone = A.graveyard;",
            "$second_drawn.zone = A.library;",
        ],
    );
}

pub(crate) fn giant_adventure_recasts_and_sacrifice_filter_rejects_creatures() {
    let source = GIANT.replace("active = B", "active = A").replace(
        "holder = B; started_with = B",
        "holder = A; started_with = A",
    );
    facts(
        &run(
            &source,
            "A cast $adventure choosing { mode_group 1 = [mode 2]; };",
            CaseCategory::Legal,
        ),
        &[
            "$adventure.zone = exile;",
            "$created_token_1.card_types = [\"Artifact\"];",
            "$created_token_1.subtypes = [\"Treasure\"];",
        ],
    );
    facts(
        &run(
            &source,
            "A cast $adventure choosing { mode_group 1 = [mode 2]; }; A cast $adventure;",
            CaseCategory::Legal,
        ),
        &[
            "$adventure.zone = battlefield;",
            "$adventure.power = 4;",
            "$adventure.toughness = 3;",
        ],
    );
    run(
        &source,
        "A activate $main ability printed 2 choosing { sacrifice = $main; };",
        CaseCategory::Illegal,
    );
    let foreign = source.replace(
        "card \"Urza's Bauble\" as $artifact { owner = A; controller = A",
        "card \"Urza's Bauble\" as $artifact { owner = B; controller = B",
    );
    run(
        &foreign,
        "A activate $main ability printed 2 choosing { sacrifice = $artifact; };",
        CaseCategory::Illegal,
    );
    // The Forest is the sacrifice, so no red source is left.
    let wrong_mana = source.replace(
        "card \"Mountain\" as $a_mountain_",
        "card \"Wastes\" as $a_mountain_",
    );
    assert_ne!(wrong_mana, source);
    run(
        &wrong_mana,
        "A activate $main ability printed 2 choosing { sacrifice = $land; };",
        CaseCategory::Illegal,
    );
}

pub(crate) fn monk_shields_any_target_and_unused_shield_expires() {
    let source = MONK.replace("state {", "definitions {\n card @hit { name = \"Generic Shield Expiration Damage\"; types = [instant]; oracle_text = \"Generic Shield Expiration Damage deals 3 damage to any target.\"; }\n card @body { name = \"Generic Shield Creature\"; types = [creature]; power = 2; toughness = 4; }\n card @walker { name = \"Generic Shield Planeswalker\"; types = [planeswalker]; loyalty = 5; }\n}\nstate {\n card @body as $body { owner = B; controller = B; zone = battlefield; }\n card @walker as $walker { owner = B; controller = B; zone = battlefield; }");
    facts(
        &run(
            &source,
            "A activate $monk ability printed 2 targeting $body; A cast $first_damage targeting $body;",
            CaseCategory::Legal,
        ),
        &["$body.damage = 2;"],
    );
    facts(
        &run(
            &source,
            "A activate $monk ability printed 2 targeting $walker; A cast $first_damage targeting $walker;",
            CaseCategory::Legal,
        ),
        &["$walker.counter[\"loyalty\"] = 3;"],
    );
    run(
        &source,
        "A activate $monk ability printed 2 targeting A; A activate $monk ability printed 2 targeting B;",
        CaseCategory::Illegal,
    );
    let end = ending(&source);
    facts(
        &run(
            &end,
            "A activate $monk ability printed 2 targeting B; A pass priority; B pass priority; B cast @hit as $hit targeting B;",
            CaseCategory::Legal,
        ),
        &["B.life = 17;"],
    );
}

pub(crate) fn admirer_ward_ignores_own_spells_and_counters_repeat_persist() {
    let source = ADMIRER.replace(
        "mana A = { colorless: 3, green: 1 };",
        "mana A = { colorless: 6, green: 2 };",
    );
    facts(
        &run(
            &source,
            "B pass priority; A cast \"Shape the Sands\" as $own targeting $admirer;",
            CaseCategory::Legal,
        ),
        &["$admirer.toughness = 6;", "stack.objects = [];"],
    );
    facts(
        &run(
            &source,
            "B pass priority; A activate $admirer ability printed 2; B pass priority; A activate $admirer ability printed 2;",
            CaseCategory::Legal,
        ),
        &[
            "$admirer.counter[\"+1/+1\"] = 2;",
            "$admirer.power = 3;",
            "$admirer.toughness = 3;",
        ],
    );
    let end = ending(&source);
    facts(
        &run(
            &end,
            "B pass priority; A activate $admirer ability printed 2; B pass priority; A pass priority;",
            CaseCategory::Legal,
        ),
        &[
            "$admirer.counter[\"+1/+1\"] = 1;",
            "$admirer.power = 2;",
            "turn.number = 4;",
        ],
    );
}

pub(crate) fn knight_warp_exiles_at_end_and_normal_cast_stays() {
    let warp = "A cast $subject choosing { mode_group 1 = [mode 2]; };";
    facts(
        &run(
            KNIGHT,
            &format!("{warp} A pass priority; B pass priority; A pass priority; B pass priority;"),
            CaseCategory::Legal,
        ),
        &["$subject.zone = exile;", "turn.number = 2;"],
    );
    let source = KNIGHT.replace("colorless: 1, white: 1", "colorless: 3, white: 1");
    facts(
        &run(
            &source,
            "A cast $subject choosing { mode_group 1 = [mode 1]; }; A pass priority; B pass priority; A pass priority; B pass priority;",
            CaseCategory::Legal,
        ),
        &["$subject.zone = battlefield;", "turn.number = 3;"],
    );
    let no_lands = KNIGHT
        .replace(
            "controller = A; zone = battlefield; }",
            "controller = A; zone = battlefield; tapped = true; }",
        )
        .replace("colorless: 1, white: 1", "colorless: 2");
    run(&no_lands, warp, CaseCategory::Illegal);
}

pub(crate) fn waterbend_rejects_opponents_turn_and_pump_expires() {
    let source = WATER.replace("active = A", "active = B").replace(
        "state {",
        "state {\n priority { holder = A; started_with = A; passed = []; }",
    );
    run(
        &source,
        "A activate $water ability printed 1;",
        CaseCategory::Illegal,
    );
    let source = ending(WATER).replace("state {", "state {\n mana A = { colorless: 4 };\n priority { holder = A; started_with = A; passed = []; }");
    let pumps = "A activate $water ability printed 1; A activate $water ability printed 1;";
    facts(
        &run(&source, pumps, CaseCategory::Legal),
        &["$water.power = 3;", "$water.toughness = 5;"],
    );
    facts(
        &run(
            &source,
            &format!("{pumps} A pass priority; B pass priority;"),
            CaseCategory::Legal,
        ),
        &[
            "$water.power = 1;",
            "$water.toughness = 3;",
            "turn.number = 4;",
        ],
    );
}
