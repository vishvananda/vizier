//! Boundary cases execute the assigned Oracle cards through the normal compiler.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const FLOCK: &str = include_str!("../../../compliance/cases/sets/KTK/monastery-flock.mtg");
const RAMPART: &str = include_str!("../../../compliance/cases/sets/ONS/crude-rampart.mtg");
const CARYATID: &str = include_str!("testdata/sylvan-caryatid-probe.mtg");
const BULWARK: &str = include_str!("../../../compliance/cases/sets/BRO/coastal-bulwark.mtg");
const RUNES: &str = include_str!("../../../compliance/cases/sets/WAR/wall-of-runes.mtg");
const WALL: &str = include_str!("../../../compliance/cases/sets/FDN/rune-sealed-wall.mtg");
const WOLF: &str = include_str!("../../../compliance/cases/sets/SOI/scourge-wolf.mtg");
const SCRATCH: &str = include_str!("testdata/start-from-scratch-probe.mtg");

fn compiler(names: &[&str]) -> CasePackCompiler {
    let mut names = names.to_vec();
    names.extend(["Island", "Mountain", "Forest", "Swamp", "Plains"]);
    CasePackCompiler::for_named_cards(&names).expect("canonical cards")
}

fn with_actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {actions} }}")
}

fn run(compiler: &CasePackCompiler, source: &str, legal: bool) -> ExecutedFixture {
    let parsed = parse_input(source, "defender-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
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
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    if legal {
        assert!(result.report.replay_checked);
    } else {
        // Prove rejection of the intended final action, after successful setup.
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(
            result.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| {
                    matches!(
                        outcome.result(),
                        proto::ActionResult::Committed | proto::ActionResult::Suspended
                    )
                })
        );
    }
    result
}

fn facts(compiler: &CasePackCompiler, source: &str, expected: &[&str]) {
    let parsed = parse_input(source, "defender-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = run(compiler, source, true);
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(output.contains(fact), "missing {fact}\n{output}");
    }
}

pub(crate) fn printed_defenders_reject_attacks() {
    let compiler = compiler(&[
        "Monastery Flock",
        "Crude Rampart",
        "Sylvan Caryatid",
        "Coastal Bulwark",
        "Wall of Runes",
        "Rune-Sealed Wall",
    ]);
    for (source, alias) in [
        (BULWARK, "bulwark"),
        (WALL, "wall"),
        (CARYATID, "white_source"),
        (RUNES, "wall"),
        (FLOCK, "flock"),
        (RAMPART, "rampart"),
    ] {
        let source = source.replace(
            "zone = hand;",
            "zone = battlefield; controlled_since = before_current_turn;",
        );
        run(
            &compiler,
            &with_actions(&source, &format!("A attack [${alias}] at B hold;")),
            false,
        );
    }
}

pub(crate) fn morph_requires_its_exact_cost_and_restores_keywords() {
    let compiler = compiler(&["Monastery Flock", "Crude Rampart"]);
    for (source, alias, remaining, keyword) in [
        (FLOCK, "flock", "blue: 3", "Flying"),
        (RAMPART, "rampart", "white: 1, colorless: 6", "Defender"),
    ] {
        let face_down = with_actions(source, &format!("A activate ${alias} ability printed 2;"));
        let result = run(&compiler, &face_down, true);
        let characteristics = result
            .fixture
            .engine
            .current_characteristics(
                crate::observe::live_aliases(&result.fixture.engine, &result.lineages)[alias],
            )
            .unwrap();
        assert_eq!(characteristics.power.unwrap().get(), 2);
        assert_eq!(characteristics.toughness.unwrap().get(), 2);
        assert!(characteristics.keywords.is_empty());
        let result = run(&compiler, source, true);
        let characteristics = result
            .fixture
            .engine
            .current_characteristics(
                crate::observe::live_aliases(&result.fixture.engine, &result.lineages)[alias],
            )
            .unwrap();
        let registry = &result
            .fixture
            .engine
            .card_pack()
            .catalog()
            .registries
            .keywords;
        assert!(
            characteristics
                .keywords
                .contains(&registry.id_for(keyword).unwrap())
        );
        assert!(
            characteristics
                .keywords
                .contains(&registry.id_for("Defender").unwrap())
        );
        let header = source
            .replace("blue: 7", remaining)
            .replace("white: 1, colorless: 10", remaining);
        let attempts = format!(
            "A activate ${alias} ability printed 2; A activate ${alias} ability printed 2;"
        );
        run(&compiler, &with_actions(&header, &attempts), false);
        let wrong_color = source
            .replace("blue: 7", "red: 4")
            .replace("white: 1, colorless: 10", "blue: 8");
        run(&compiler, &with_actions(&wrong_color, &attempts), false);
        let short = source
            .replace("blue: 7", "blue: 2")
            .replace("white: 1, colorless: 10", "white: 1, colorless: 1");
        run(
            &compiler,
            &with_actions(&short, &format!("A activate ${alias} ability printed 2;")),
            false,
        );
    }
}

pub(crate) fn flock_blocks_a_flyer_while_rampart_cannot() {
    let compiler = compiler(&["Monastery Flock", "Crude Rampart"]);
    for (source, alias, legal) in [(FLOCK, "flock", true), (RAMPART, "rampart", false)] {
        let source = source.replace("zone = hand;", "zone = battlefield; controlled_since = before_current_turn;")
            .replace("state {", "definitions { card @flyer { name = \"Generic Flying Attacker\"; types = [creature]; power = 3; toughness = 2; abilities { keyword flying; } } }\nstate {\n turn { number = 2; active = B; phase = precombat_main; step = none; }\n card @flyer as $flyer { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }");
        let actions = format!("B attack [$flyer] at A hold; A block [${alias} -> $flyer];");
        let source = with_actions(&source, &actions);
        if legal {
            facts(
                &compiler,
                &source,
                &[
                    "A.life = 20;",
                    "$flock.damage = 3;",
                    "$flock.zone = battlefield;",
                ],
            );
        } else {
            run(&compiler, &source, false);
        }
    }
}

pub(crate) fn caryatid_hexproof_allows_its_controller_and_rejects_opponents() {
    let compiler = compiler(&[
        "Sylvan Caryatid",
        "Murder",
        "Eager Cadet",
        "Merfolk of the Pearl Trident",
        "Muck Rats",
        "Dwarven Trader",
        "Willow Elf",
    ]);
    let opponent = CARYATID.replace("state {", "state {\n mana B = { black: 2, colorless: 1 };");
    run(
        &compiler,
        &with_actions(
            &opponent,
            "A pass priority; B cast \"Murder\" as $removal targeting $white_source;",
        ),
        false,
    );
    let controller = CARYATID.replace(
        "white: 0, blue: 0, black: 0, red: 0, green: 0",
        "black: 2, colorless: 1",
    );
    facts(
        &compiler,
        &with_actions(
            &controller,
            "A cast \"Murder\" as $removal targeting $white_source;",
        ),
        &["$white_source.zone = A.graveyard;"],
    );
    // Five spells consume exactly five activations; there is no sixth mana.
    let actions = CARYATID
        .split_once("actions {")
        .unwrap()
        .1
        .trim_end()
        .trim_end_matches('}');
    run(
        &compiler,
        &with_actions(
            CARYATID,
            &format!("{actions} A cast \"Eager Cadet\" as $extra;"),
        ),
        false,
    );
    let source = CARYATID
        .replace(
            "zone = battlefield;\n    controlled_since = before_current_turn;",
            "zone = hand;",
        )
        .replace(
            "white: 0, blue: 0, black: 0, red: 0, green: 0",
            "green: 1, colorless: 1",
        );
    run(
        &compiler,
        &with_actions(&source, "A cast $white_source; A cast $white_spell;"),
        false,
    );
}

pub(crate) fn surveil_costs_and_optional_keep_are_enforced() {
    let compiler = compiler(&["Coastal Bulwark", "Rune-Sealed Wall"]);
    for (source, alias, ability) in [(BULWARK, "bulwark", 3), (WALL, "wall", 2)] {
        let activate = format!("A activate ${alias} ability printed {ability};");
        let keep = format!("{activate} A choose for ${alias} choice 0 = ${alias};");
        facts(
            &compiler,
            &with_actions(source, &keep),
            &[
                "A.library.objects = [$bottom, $top];",
                "$top.zone = A.library;",
            ],
        );
        for answer in [
            format!("B choose for ${alias} choice 0 = ${alias};"),
            "A choose for $keeper choice 0 = $keeper;".to_owned(),
            format!("A choose for ${alias} choice 0 = $keeper;"),
        ] {
            run(
                &compiler,
                &with_actions(source, &format!("{activate} {answer}")),
                false,
            );
        }
        let moved = format!("{activate} A choose for ${alias} choice 0 = $top;");
        run(
            &compiler,
            &with_actions(source, &format!("{moved} {activate}")),
            false,
        );
        let sick = source
            .replace("zone = battlefield;", "zone = hand;")
            .replace("  mana A = { colorless: 4 };", "")
            .replace("state {", "state { mana A = { blue: 1, colorless: 6 };");
        run(
            &compiler,
            &with_actions(&sick, &format!("A cast ${alias}; {activate}")),
            false,
        );
    }
    let source = BULWARK.replace("colorless: 4", "colorless: 1").replace(
        "controller = A; zone = battlefield; }",
        "controller = A; zone = battlefield; tapped = true; }",
    );
    run(
        &compiler,
        &with_actions(&source, "A activate $bulwark ability printed 3;"),
        false,
    );
}

pub(crate) fn bulwark_bonus_ends_when_the_last_controlled_island_leaves() {
    let compiler = compiler(&["Coastal Bulwark"]);
    let source = BULWARK.replace("state {", "definitions {\n card @removal { name = \"Generic Land Removal\"; types = [instant]; abilities { spell destroy_target card_type land; } }\n}\nstate {");
    facts(
        &compiler,
        &with_actions(&source, "A pass priority;"),
        &["$bulwark.power = 3;", "$unbuffed.power = 1;"],
    );
    facts(
        &compiler,
        &with_actions(&source, "A cast @removal as $remove_one targeting $island;"),
        &["$bulwark.power = 3;"],
    );
    facts(
        &compiler,
        &with_actions(
            &source,
            "A cast @removal as $remove_one targeting $island; A cast @removal as $remove_two targeting $other_island;",
        ),
        &["$bulwark.power = 1;"],
    );
}

pub(crate) fn scry_can_keep_the_top_card_without_drawing() {
    let compiler = compiler(&["Wall of Runes"]);
    let source = with_actions(
        RUNES,
        "A cast $wall hold; A pass priority; B pass priority;
        A pass priority; B pass priority; A choose for $wall choice 0 = ordered [];",
    );
    facts(
        &compiler,
        &source,
        &[
            "A.library.objects = [$bottom, $top];",
            "A.cards_drawn = 0;",
            "stack.objects = [];",
        ],
    );
}

pub(crate) fn delirium_counts_distinct_types_in_its_controllers_graveyard() {
    let compiler = compiler(&[
        "Scourge Wolf",
        "Dwarven Trader",
        "Phyrexian Walker",
        "Grizzly Bears",
    ]);
    let artifact = "card oracle \"17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24\" as $artifact";
    let creature = "card oracle \"b40c5f3e-7080-4828-9215-79727c7a911f\" as $creature { owner = A; zone = graveyard; }";
    assert!(
        WOLF.contains(&format!("{artifact} {{ owner = A;")) && WOLF.contains(creature),
        "printed graveyard anchors"
    );
    let near_miss = WOLF.replace(
        &format!("{artifact} {{ owner = A;"),
        &format!("{artifact} {{ owner = B;"),
    );
    facts(&compiler, &near_miss, &["B.life = 18;"]);
    let duplicate = WOLF.replace(
        artifact,
        "card oracle \"b40c5f3e-7080-4828-9215-79727c7a911f\" as $artifact",
    );
    facts(&compiler, &duplicate, &["B.life = 18;"]);
    // A single artifact creature contributes both card types.
    let multiple = WOLF
        .replace(
            artifact,
            "card oracle \"7af75024-6c9b-4844-aeb6-81de25464822\" as $artifact",
        )
        .replace(creature, "");
    facts(&compiler, &multiple, &["B.life = 16;"]);
    let first_strike = near_miss.replace(
        "state {",
        "state {\n  card oracle \"14c8f55d-d177-4c25-a931-ebeb9e6062a0\" as $blocker { owner = B; controller = B; zone = battlefield; }",
    );
    facts(
        &compiler,
        &with_actions(
            &first_strike,
            "A attack [$wolf] at B hold; B block [$blocker -> $wolf];",
        ),
        &[
            "$wolf.zone = battlefield;",
            "$wolf.damage = 0;",
            "$blocker.zone = B.graveyard;",
        ],
    );
}

pub(crate) fn scratch_requires_one_mode_and_an_appropriate_target() {
    let compiler = compiler(&["Start from Scratch"]);
    for (modes, target) in [
        ("mode 1, mode 2", "$artifact"),
        ("", "B"),
        ("mode 2", "$creature"),
        ("mode 2", "B"),
        ("mode 1", "$artifact"),
    ] {
        let actions = format!(
            "A cast $damage choosing {{ mode_group 1 = [{modes}]; target_group 1 = [{target}]; }};"
        );
        run(&compiler, &with_actions(SCRATCH, &actions), false);
    }
    facts(
        &compiler,
        &with_actions(
            SCRATCH,
            "A cast $damage choosing { mode_group 1 = [mode 1]; target_group 1 = [A]; };",
        ),
        &["A.life = 19;", "$artifact.zone = battlefield;"],
    );
}
