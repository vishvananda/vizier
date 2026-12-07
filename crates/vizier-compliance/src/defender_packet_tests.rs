//! Counterexamples execute the catalog Oracle cards used by the set cases.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const BATTLEMENTS: &str = include_str!("testdata/warded-battlements-probe.mtg");
const BLOOD: &str = include_str!("../../../compliance/cases/sets/MRD/wall-of-blood.mtg");
const GLARE: &str = include_str!("testdata/wall-of-glare-probe.mtg");
const SHIFTING: &str = include_str!("../../../compliance/cases/sets/STH/shifting-wall.mtg");
const MULCH: &str = include_str!("testdata/wall-of-mulch-probe.mtg");
const BARRIER: &str = include_str!("../../../compliance/cases/sets/MMQ/stinging-barrier.mtg");
const TANGLECORD: &str = include_str!("../../../compliance/cases/sets/SOM/wall-of-tanglecord.mtg");
const WATCHDOG_PRINTED: &str =
    include_str!("../../../compliance/cases/sets/RNA/resolute-watchdog.mtg");
// Retain the exact local destruction spell for color and damage mutations.
const WATCHDOG: &str = include_str!("testdata/resolute-watchdog-mutation.mtg");

const SCARECROW: &str = include_str!("testdata/shire-scarecrow-probe.mtg");
const QUICKSILVER: &str = include_str!("../../../compliance/cases/sets/PCY/quicksilver-wall.mtg");
const AMARANTHINE: &str = include_str!("testdata/amaranthine-wall-probe.mtg");
const FORT: &str = include_str!("../../../compliance/cases/sets/USG/mobile-fort.mtg");
const JURY: &str = include_str!("testdata/soulsworn-jury-probe.mtg");
const ANCESTOR: &str = include_str!("../../../compliance/cases/sets/RAV/benevolent-ancestor.mtg");
const ALABASTER: &str = include_str!("testdata/alabaster-wall-probe.mtg");
const BULWARK: &str = include_str!("../../../compliance/cases/sets/ROE/reinforced-bulwark.mtg");

fn execute_session() -> impl FnMut(
    &str,
    CaseCategory,
) -> (
    crate::ExecutedFixture,
    vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
) {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Warded Battlements",
        "Wall of Blood",
        "Wall of Glare",
        "Shifting Wall",
        "Wall of Mulch",
        "Stinging Barrier",
        "Wall of Tanglecord",
        "Resolute Watchdog",
        "Grizzly Bears",
        "Phantom Monster",
        "Forest",
        "Island",
        "Mountain",
        "Swamp",
        "Plains",
        "Shire Scarecrow",
        "Eager Cadet",
        "Merfolk of the Pearl Trident",
        "Fume Spitter",
        "Dwarven Trader",
        "Willow Elf",
        "Quicksilver Wall",
        "Amaranthine Wall",
        "Murder",
        "Mobile Fort",
        "Soulsworn Jury",
        "Balduvian Bears",
        "Moment's Peace",
        "Fog",
        "Lightning Bolt",
        "Benevolent Ancestor",
        "Alabaster Wall",
        "Reinforced Bulwark",
        "Urza's Bauble",
        "Island",
        "Mountain",
        "Plains",
        "Forest",
        "Swamp",
    ])
    .expect("canonical cards");
    let mut packs = std::collections::BTreeMap::new();
    move |source, expected| {
        let parsed = parse_input(source, "defender-counterexample.mtg").expect("parse");
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).expect("overlay"))
            .clone();
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let result = execute_fixture(fixture, &input).expect("execute");
        assert_eq!(
            result.report.category, expected,
            "{:?}\n{source}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "earlier rejection: {:?}",
            result.report.diagnostic
        );
        let committed = vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed;
        let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            result.report.outcomes[..preceding]
                .iter()
                .all(|o| o.result() == committed)
        );
        if expected == CaseCategory::Legal {
            assert!(result.report.replay_checked);
        }
        (result, input)
    }
}

fn session() -> impl FnMut(&str, CaseCategory) -> String {
    let mut execute = execute_session();
    move |source, expected| {
        let (result, input) = execute(source, expected);
        serialize_observation(&observe(&result, &input).expect("observe")).expect("serialize")
    }
}

fn actions(source: &str, body: &str) -> String {
    let prefix = source.split_once("actions {").expect("actions").0;
    format!("{prefix}actions {{ {body} }}")
}

fn scenario(definitions: &str, state: &str, actions: &str) -> String {
    format!(
        r#"
compliance = 3;
id = "test.defender_packet";
case = "Oracle defender counterexample";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{ {definitions} }}
state {{ {state} }}
actions {{ {actions} }}
"#
    )
}

fn ending(source: &str) -> String {
    let source = source.replace(
        "phase = precombat_main; step = none",
        "phase = ending; step = end",
    );
    source.replacen(
        "state {",
        "state {\n  card \"Island\" as $draw { owner = A; zone = library; }",
        1,
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(output.contains(fact), "missing {fact}: {output}");
    }
}

fn every_unmodified_defender_rejects_attacking(run: &mut impl FnMut(&str, CaseCategory) -> String) {
    for (source, alias) in [
        (SCARECROW, "scarecrow"),
        (QUICKSILVER, "wall"),
        (AMARANTHINE, "wall"),
        (FORT, "fort"),
        (JURY, "jury"),
        (ANCESTOR, "ancestor"),
        (ALABASTER, "wall"),
        (BULWARK, "bulwark"),
    ] {
        let source = source.replace("active = B", "active = A").replace(
            "holder = B; started_with = B",
            "holder = A; started_with = A",
        );
        run(
            &actions(&source, &format!("A attack [${alias}] at B;")),
            CaseCategory::Illegal,
        );
    }
}

fn scarecrow_colors_payment_limit_and_independent_instances(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    for spell in [
        "Eager Cadet",
        "Merfolk of the Pearl Trident",
        "Fume Spitter",
        "Dwarven Trader",
        "Willow Elf",
    ] {
        let source = SCARECROW
            .replace("Willow Elf", spell)
            .replace("mana A = { white: 1 }", "mana A = { colorless: 1 }")
            .replace("controlled_since = before_current_turn;", "tapped = true;");
        facts(
            &run(&source, CaseCategory::Legal),
            &["$green_spell.zone = battlefield;"],
        );
    }
    let source = SCARECROW.replace("white: 1", "white: 2");
    let twice = actions(
        &source,
        r#"A cast "Willow Elf" as $green_spell; A cast "Willow Elf" as $second_spell;"#,
    );
    facts(
        &run(&twice, CaseCategory::Illegal),
        &["$green_spell.zone = battlefield;"],
    );
    run(
        &SCARECROW.replace("white: 1", "white: 0"),
        CaseCategory::Illegal,
    );
    let source = source.replacen("mana A =", "card \"Shire Scarecrow\" as $other { owner = A; controller = A; zone = battlefield; }\n  mana A =", 1);
    facts(
        &run(
            &actions(
                &source,
                r#"A cast "Willow Elf" as $green_spell; A cast "Willow Elf" as $second_spell;"#,
            ),
            CaseCategory::Legal,
        ),
        &[
            "$green_spell.zone = battlefield;",
            "$second_spell.zone = battlefield;",
        ],
    );
}

fn fort_repeat_payment_cleanup_and_new_turn_activation(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    let source = FORT.replace("red: 3", "red: 6");
    let output = run(
        &actions(
            &source,
            "A activate $fort ability printed 2; A activate $fort ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    facts(&output, &["$fort.power = 3;", "$fort.toughness = 5;"]);
    run(
        &actions(
            &FORT.replace("red: 3", "red: 2"),
            "A activate $fort ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    // Activate on B's end step, then try to attack on A's next turn.
    let source = FORT.replacen("state {", "state {\n  turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }\n  priority { holder = B; started_with = B; passed = []; }\n  card \"Island\" as $draw { owner = A; zone = library; }", 1);
    let prefix =
        "B pass priority; A activate $fort ability printed 2; B pass priority; A pass priority;";
    let output = run(
        &actions(&source, &format!("{prefix} A attack [$fort] at B;")),
        CaseCategory::Illegal,
    );
    facts(
        &output,
        &[
            "$fort.power = 0;",
            "$fort.toughness = 6;",
            "turn.number = 3;",
        ],
    );
    let source = source.replacen("mana A =", "card \"Plains\" as $p1 { owner = A; controller = A; zone = battlefield; }\n  card \"Plains\" as $p2 { owner = A; controller = A; zone = battlefield; }\n  card \"Plains\" as $p3 { owner = A; controller = A; zone = battlefield; }\n  mana A =", 1);
    let output = run(
        &actions(
            &source,
            &format!("{prefix} A activate $fort ability printed 2; A attack [$fort] at B;"),
        ),
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$fort.power = 3;",
            "$fort.toughness = 5;",
            "$fort.tapped = true;",
        ],
    );
}

fn amaranthine_resists_destroy_only_until_cleanup(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    let source = AMARANTHINE.replace("state {", "state { mana B = { black: 2, colorless: 1 };");
    let output = run(
        &actions(
            &source,
            r#"B pass priority; A activate $wall ability printed 2; B cast "Murder" as $destroy targeting $wall;"#,
        ),
        CaseCategory::Legal,
    );
    facts(
        &output,
        &["$wall.zone = battlefield;", "$destroy.zone = B.graveyard;"],
    );
    let cleanup = ending(AMARANTHINE).replace(
        "state {",
        r#"state {
  card "Swamp" as $first_mana { owner = A; zone = battlefield; }
  card "Swamp" as $second_mana { owner = A; zone = battlefield; }
  card "Swamp" as $third_mana { owner = A; zone = battlefield; }"#,
    );
    let output = run(
        &actions(
            &cleanup,
            r#"B pass priority; A activate $wall ability printed 2; B pass priority; A pass priority;
               A activate $first_mana ability printed 1; A activate $second_mana ability printed 1;
               A activate $third_mana ability printed 1; A cast "Murder" as $destroy targeting $wall;"#,
        ),
        CaseCategory::Legal,
    );
    facts(&output, &["$wall.zone = A.graveyard;", "turn.number = 3;"]);
    run(
        &actions(
            &source.replace("white: 2", "white: 1"),
            "B pass priority; A activate $wall ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
}

fn quicksilver_uses_activators_payment_and_owners_hand(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    let source = QUICKSILVER.replace("owner = A; controller = A", "owner = B; controller = A");
    facts(
        &run(&source, CaseCategory::Legal),
        &["$wall.zone = B.hand;"],
    );
    run(
        &actions(
            &QUICKSILVER.replace("white: 4", "white: 3"),
            "B activate $wall ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    let source = QUICKSILVER.replace("mana B", "mana A");
    run(
        &actions(&source, "B activate $wall ability printed 2;"),
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &actions(
                &source,
                "B pass priority; A activate $wall ability printed 2;",
            ),
            CaseCategory::Legal,
        ),
        &["$wall.zone = A.hand;"],
    );
}

fn jury_rejects_noncreature_spells_and_missing_blue(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    let source = JURY.replace("\"Balduvian Bears\"", "\"Moment's Peace\"");
    let output = run(&source, CaseCategory::Illegal);
    facts(
        &output,
        &["$jury.zone = battlefield;", "$creature_spell.zone = stack;"],
    );
    run(
        &JURY.replace("blue: 1, white: 1", "white: 2"),
        CaseCategory::Illegal,
    );
    run(
        &JURY.replace("blue: 1, white: 1", "blue: 1"),
        CaseCategory::Illegal,
    );
    let held = actions(
        JURY,
        "B cast \"Balduvian Bears\" as $creature_spell hold; B pass priority; A activate $jury ability printed 2 targeting $creature_spell hold;",
    );
    let (result, _) = execute_session()(&held, CaseCategory::Legal);
    let state = result.fixture.engine.state();
    let lineage = result.lineages["jury"];
    let jury = state
        .objects()
        .iter()
        .find_map(|(_, object)| {
            (object.provenance.lineage == lineage && state.active_object(object.id).is_some())
                .then_some(object)
        })
        .expect("live jury incarnation");
    let region = state
        .active_instance()
        .regions
        .get(jury.location.region)
        .expect("jury region");
    assert_eq!(region.kind, vizier_magic::state::ZoneKind::Graveyard);
    assert_eq!(
        region.scope,
        vizier_magic::state::RegionScope::Player(result.fixture.players["A"])
    );
    let stack = state
        .active_instance()
        .regions
        .iter()
        .find_map(|(_, region)| {
            (region.kind == vizier_magic::state::ZoneKind::Stack).then_some(region)
        })
        .expect("stack region");
    assert_eq!(stack.loose_objects.len(), 2);
}

fn prevention_consumes_one_damage_and_requires_ready_tap_source(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    for (source, alias, activation) in [
        (
            ANCESTOR,
            "ancestor",
            "A activate $ancestor ability printed 2 targeting B;",
        ),
        (
            ALABASTER,
            "wall",
            "A activate $wall ability printed 2 targeting B;",
        ),
        (BULWARK, "bulwark", "A activate $bulwark ability printed 2;"),
    ] {
        let target = if alias == "bulwark" { "A" } else { "B" };
        let source = source.replace("red: 1", "red: 2");
        let output = run(
            &actions(
                &source,
                &format!(
                    "{activation} A pass priority; B cast \"Lightning Bolt\" as $first targeting {target}; A pass priority; B cast \"Lightning Bolt\" as $second targeting {target};"
                ),
            ),
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                &format!("{target}.life = 15;"),
                &format!("${alias}.tapped = true;"),
            ],
        );
        run(
            &actions(&source, &format!("{activation} {activation}")),
            CaseCategory::Illegal,
        );
        let sick = source
            .replacen(
                "owner = A; controller = A; zone = battlefield;",
                "owner = A; controller = A; zone = hand;",
                1,
            )
            .replacen("state {", "state {\n  mana A = { white: 3 };", 1);
        run(
            &actions(&sick, &format!("A cast ${alias}; {activation}")),
            CaseCategory::Illegal,
        );
    }
}

fn prevention_unused_shields_expire_and_you_excludes_opponent(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    for (source, activation, target) in [
        (
            ANCESTOR,
            "A activate $ancestor ability printed 2 targeting B;",
            "B",
        ),
        (
            ALABASTER,
            "A activate $wall ability printed 2 targeting B;",
            "B",
        ),
        (BULWARK, "A activate $bulwark ability printed 2;", "A"),
    ] {
        let source = source.replacen("state {", "state {\n  turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }\n  priority { holder = B; started_with = B; passed = []; }\n  card \"Island\" as $draw { owner = A; zone = library; }\n  card \"Mountain\" as $red { owner = A; controller = A; zone = battlefield; }", 1);
        let output = run(
            &actions(
                &source,
                &format!(
                    "B pass priority; {activation} B pass priority; A pass priority; A cast \"Lightning Bolt\" as $blast targeting {target};"
                ),
            ),
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[&format!("{target}.life = 17;"), "turn.number = 3;"],
        );
    }
    let output = run(
        &BULWARK.replace("targeting A", "targeting B"),
        CaseCategory::Legal,
    );
    facts(&output, &["A.life = 20;", "B.life = 17;"]);
    let source = ANCESTOR.replace("targeting B", "targeting A");
    facts(&run(&source, CaseCategory::Legal), &["A.life = 18;"]);
}

fn any_target_prevention_covers_creatures_and_planeswalkers_only(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    for name in ["Benevolent Ancestor", "Alabaster Wall"] {
        let source = ALABASTER.replace("Alabaster Wall", name);
        facts(
            &run(&source, CaseCategory::Legal),
            &["$patient.damage = 2;"],
        );
        let source = source.replacen("state {", "definitions {\n  card @walker { name = \"Generic Shield Walker\"; types = [planeswalker]; loyalty = 7; }\n}\n\nstate {\n  card @walker as $walker { owner = B; controller = B; zone = battlefield; }\n  card \"Island\" as $land { owner = A; controller = A; zone = battlefield; }", 1);
        facts(
            &run(
                &source.replace("targeting $patient", "targeting $walker"),
                CaseCategory::Legal,
            ),
            &["$walker.counter[\"loyalty\"] = 5;"],
        );
        run(
            &actions(
                &source,
                "A activate $wall ability printed 2 targeting $land;",
            ),
            CaseCategory::Illegal,
        );
    }
}

fn scarecrow_limit_resets_on_the_next_players_turn(
    run: &mut impl FnMut(&str, CaseCategory) -> String,
) {
    let source = SCARECROW.replacen("state {", "state {\n  turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }\n  priority { holder = B; started_with = B; passed = []; }\n  card \"Island\" as $draw { owner = A; zone = library; }\n  card \"Plains\" as $white { owner = A; controller = A; zone = battlefield; tapped = true; }", 1);
    let output = run(
        &actions(
            &source,
            "B pass priority; A cast \"Fog\" as $first; B pass priority; A pass priority; A cast \"Fog\" as $second;",
        ),
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$first.zone = A.graveyard;",
            "$second.zone = A.graveyard;",
            "turn.number = 3;",
        ],
    );
}

pub(crate) fn assert_defender_activation_contracts() {
    let mut run = session();
    every_unmodified_defender_rejects_attacking(&mut run);
    scarecrow_colors_payment_limit_and_independent_instances(&mut run);
    fort_repeat_payment_cleanup_and_new_turn_activation(&mut run);
    amaranthine_resists_destroy_only_until_cleanup(&mut run);
    quicksilver_uses_activators_payment_and_owners_hand(&mut run);
    jury_rejects_noncreature_spells_and_missing_blue(&mut run);
    prevention_consumes_one_damage_and_requires_ready_tap_source(&mut run);
    prevention_unused_shields_expire_and_you_excludes_opponent(&mut run);
    any_target_prevention_covers_creatures_and_planeswalkers_only(&mut run);
    scarecrow_limit_resets_on_the_next_players_turn(&mut run);
}

pub(crate) fn every_catalog_defender_rejects_attacking() {
    let mut run = session();
    for card in [
        "Warded Battlements",
        "Wall of Blood",
        "Wall of Glare",
        "Shifting Wall",
        "Wall of Mulch",
        "Stinging Barrier",
        "Wall of Tanglecord",
        "Resolute Watchdog",
    ] {
        let source = scenario(
            "",
            &format!(
                r#"
            card "{card}" as $wall {{
                owner = A; controller = A; zone = battlefield;
                controlled_since = before_current_turn; counters = {{ "+1/+1": 1 }};
            }}"#
            ),
            "A attack [$wall] at B hold;",
        );
        run(&source, CaseCategory::Illegal);
    }
}

pub(crate) fn attacking_buff_follows_controller_and_stacks() {
    let mut run = session();
    let opponent_wall = BATTLEMENTS.replace(
        "state {",
        r#"state {
        card "Warded Battlements" as $opponent_wall {
            owner = B; controller = B; zone = battlefield;
        }"#,
    );
    facts(
        &run(&opponent_wall, CaseCategory::Legal),
        &[
            "$attacker.power = 3;",
            "$attacker.toughness = 2;",
            "$idle.power = 2;",
        ],
    );
    let second_wall = opponent_wall.replace(
        "state {",
        r#"state {
        card "Warded Battlements" as $second_wall {
            owner = A; controller = A; zone = battlefield;
        }"#,
    );
    facts(
        &run(&second_wall, CaseCategory::Legal),
        &["$attacker.power = 4;", "$idle.power = 2;"],
    );
    let enemy_attack = scenario(
        "",
        r#"
        card "Warded Battlements" as $wall { owner = B; controller = B; zone = battlefield; }
        card "Grizzly Bears" as $attacker {
            owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn;
        }"#,
        "A attack [$attacker] at B hold;",
    );
    facts(
        &run(&enemy_attack, CaseCategory::Legal),
        &["$attacker.power = 2;"],
    );
}

pub(crate) fn life_pumps_stack_only_on_their_source_and_expire() {
    let mut run = session();
    let source = BLOOD.replace(
        "state {",
        r#"state {
        card "Wall of Blood" as $other { owner = A; controller = A; zone = battlefield; }"#,
    );
    let repeated = actions(
        &source,
        "A activate $wall ability printed 2; A activate $wall ability printed 2; checkpoint;",
    );
    facts(
        &run(&repeated, CaseCategory::Legal),
        &[
            "A.life = 18;",
            "$wall.power = 2;",
            "$wall.toughness = 4;",
            "$other.power = 0;",
            "$other.toughness = 2;",
        ],
    );
    let low_life = actions(
        &source.replace("life = 20", "life = 2"),
        "A activate $wall ability printed 2;",
    );
    facts(
        &run(&low_life, CaseCategory::Legal),
        &["A.life = 1;", "$wall.power = 1;"],
    );
    let cleanup = scenario(
        "",
        r#"
        turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }
        priority { holder = B; started_with = B; passed = []; }
        card "Wall of Blood" as $wall { owner = B; controller = B; zone = battlefield; }
        card "Island" as $draw { owner = A; zone = library; }"#,
        "B activate $wall ability printed 2; checkpoint; B pass priority; A pass priority;",
    );
    facts(
        &run(&cleanup, CaseCategory::Legal),
        &["B.life = 19;", "$wall.power = 0;", "$wall.toughness = 2;"],
    );
}

pub(crate) fn unlimited_blocking_stops_every_attacker() {
    let mut run = session();
    facts(
        &run(GLARE, CaseCategory::Legal),
        &[
            "B.life = 20;",
            "$wall.damage = 3;",
            "$wall.zone = battlefield;",
        ],
    );
    let ordinary = GLARE.replace("\"Wall of Glare\"", "\"Wall of Blood\"");
    run(&ordinary, CaseCategory::Illegal);
}

pub(crate) fn variable_entry_counters_use_each_spells_x() {
    let mut run = session();
    for x in [0, 1, 5] {
        let source = SHIFTING
            .replace("colorless: 3", &format!("colorless: {x}"))
            .replace("variable x = 3", &format!("variable x = {x}"));
        let output = run(&source, CaseCategory::Legal);
        if x == 0 {
            facts(&output, &["$wall.zone = A.graveyard;"]);
        } else {
            facts(
                &output,
                &[
                    &format!("$wall.counter[\"+1/+1\"] = {x};"),
                    &format!("$wall.power = {x};"),
                    &format!("$wall.toughness = {x};"),
                ],
            );
        }
    }
    let source = SHIFTING.replace("colorless: 3", "colorless: 7").replace(
        "state {",
        r#"state {
        card "Shifting Wall" as $second { owner = A; zone = hand; }"#,
    );
    let source = actions(
        &source,
        "A cast $wall choosing { variable x = 2; }; A cast $second choosing { variable x = 5; }; checkpoint;",
    );
    facts(
        &run(&source, CaseCategory::Legal),
        &[
            "$wall.counter[\"+1/+1\"] = 2;",
            "$second.counter[\"+1/+1\"] = 5;",
        ],
    );
}

pub(crate) fn sacrifice_wall_cost_accepts_self_and_rejects_wrong_subtypes_and_controllers() {
    let mut run = session();
    let self_sacrifice = actions(
        MULCH,
        "A activate $mulch ability printed 2 choosing { sacrifice = $mulch; };",
    );
    facts(
        &run(&self_sacrifice, CaseCategory::Legal),
        &[
            "$mulch.zone = A.graveyard;",
            "$wall.zone = battlefield;",
            "$drawn.zone = A.hand;",
        ],
    );
    run(
        &MULCH.replace(
            "card \"Tundra Wall\" as $wall",
            "card \"Grizzly Bears\" as $wall",
        ),
        CaseCategory::Illegal,
    );
    run(
        &MULCH.replace(
            "card \"Tundra Wall\" as $wall { owner = A; controller = A;",
            "card \"Tundra Wall\" as $wall { owner = B; controller = B;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &MULCH.replace("green: 1", "colorless: 1"),
        CaseCategory::Illegal,
    );
    let repeated = MULCH.replace("green: 1", "green: 2").replace(
        "state {",
        "state { card \"Urza's Bauble\" as $second_draw { owner = A; zone = library; }",
    );
    let repeated = actions(
        &repeated,
        "A activate $mulch ability printed 2 choosing { sacrifice = $wall; }; A activate $mulch ability printed 2 choosing { sacrifice = $mulch; };",
    );
    facts(
        &run(&repeated, CaseCategory::Legal),
        &[
            "A.cards_drawn = 2;",
            "$mulch.zone = A.graveyard;",
            "$wall.zone = A.graveyard;",
        ],
    );
}

pub(crate) fn any_target_damage_pays_mana_and_tap_and_checks_summoning_sickness() {
    let mut run = session();
    for target in ["A", "B", "$target", "$barrier", "$walker"] {
        let source = BARRIER.replace("state {", r#"definitions {
            card @walker { name = "Generic Durable Planeswalker"; types = [planeswalker]; loyalty = 7; }
        }
        state { card @walker as $walker { owner = B; controller = B; zone = battlefield; }"#);
        let source = actions(
            &source,
            &format!("A activate $barrier ability printed 2 targeting {target};"),
        );
        let output = run(&source, CaseCategory::Legal);
        facts(&output, &["$barrier.tapped = true;"]);
        let fact = match target {
            "A" => "A.life = 19;",
            "B" => "B.life = 19;",
            "$target" => "$target.damage = 1;",
            "$barrier" => "$barrier.damage = 1;",
            _ => "$walker.counter[\"loyalty\"] = 6;",
        };
        facts(&output, &[fact]);
    }
    run(
        &BARRIER.replace("blue: 1", "colorless: 1"),
        CaseCategory::Illegal,
    );
    let newly_cast = BARRIER.replace("blue: 1", "blue: 3, colorless: 2").replace(
        "owner = A; controller = A; zone = battlefield;",
        "owner = A; zone = hand;",
    );
    run(
        &actions(
            &newly_cast,
            "A cast $barrier; A activate $barrier ability printed 2 targeting $target;",
        ),
        CaseCategory::Illegal,
    );
    let repeated = actions(
        &BARRIER.replace("blue: 1", "blue: 2"),
        "A activate $barrier ability printed 2 targeting B; A activate $barrier ability printed 2 targeting B;",
    );
    facts(&run(&repeated, CaseCategory::Illegal), &["B.life = 19;"]);
    let land = BARRIER.replace(
        "state {",
        "state { card \"Forest\" as $land { owner = B; controller = B; zone = battlefield; }",
    );
    run(
        &actions(
            &land,
            "A activate $barrier ability printed 2 targeting $land;",
        ),
        CaseCategory::Illegal,
    );
}

pub(crate) fn reach_is_paid_and_expires_at_cleanup() {
    let mut run = session();
    run(
        &actions(
            TANGLECORD,
            "A attack [$flyer] at B hold; A pass priority; B block [$wall -> $flyer];",
        ),
        CaseCategory::Illegal,
    );
    facts(
        &run(TANGLECORD, CaseCategory::Legal),
        &[
            "$forest.tapped = true;",
            "$wall.damage = 3;",
            "B.life = 20;",
        ],
    );
    let cleanup = scenario(
        "",
        r#"
        turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }
        priority { holder = B; started_with = B; passed = []; }
        mana B = { green: 1 };
        card "Wall of Tanglecord" as $wall { owner = B; controller = B; zone = battlefield; }
        card "Phantom Monster" as $flyer { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
        card "Island" as $draw { owner = A; zone = library; }"#,
        "B activate $wall ability printed 2; checkpoint; B pass priority; A pass priority; A attack [$flyer] at B hold; A pass priority; B block [$wall -> $flyer];",
    );
    run(&cleanup, CaseCategory::Illegal);
}

pub(crate) fn indestructible_requires_your_creature_survives_source_sacrifice_and_expires() {
    let mut run = session();
    run(WATCHDOG_PRINTED, CaseCategory::Legal);
    run(
        &actions(
            &WATCHDOG.replace(
                "card \"Grizzly Bears\" as $target {\n    owner = A; controller = A;",
                "card \"Grizzly Bears\" as $target {\n    owner = B; controller = B;",
            ),
            "A activate $watchdog ability printed 2 targeting $target;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            WATCHDOG,
            "A activate $watchdog ability printed 2 targeting A;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &WATCHDOG.replace("colorless: 1, black: 1", "colorless: 0"),
            "A activate $watchdog ability printed 2 targeting $target;",
        ),
        CaseCategory::Illegal,
    );
    let checkpoint = actions(
        WATCHDOG,
        "A activate $watchdog ability printed 2 targeting $target; checkpoint; A cast @destroy as $destroy targeting $target;",
    );
    facts(
        &run(&checkpoint, CaseCategory::Legal),
        &[
            "$watchdog.zone = A.graveyard;",
            "$target.zone = battlefield;",
        ],
    );
    let damage = WATCHDOG.replace(
        "spell destroy_target card_type creature",
        "spell deal_damage target 3",
    );
    facts(
        &run(&damage, CaseCategory::Legal),
        &["$target.zone = battlefield;", "$target.damage = 3;"],
    );
    let cleanup = WATCHDOG
        .replace(
            "state {",
            r#"state {
        turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }
        priority { holder = B; started_with = B; passed = []; }
        mana B = { colorless: 1 };
        card "Island" as $draw { owner = A; zone = library; }"#,
        )
        .replace(
            "card \"Resolute Watchdog\" as $watchdog {\n    owner = A; controller = A;",
            "card \"Resolute Watchdog\" as $watchdog {\n    owner = B; controller = B;",
        )
        .replace(
            "card \"Grizzly Bears\" as $target {\n    owner = A; controller = A;",
            "card \"Grizzly Bears\" as $target {\n    owner = B; controller = B;",
        )
        .replace(
            "mana A = { colorless: 1, black: 1 };",
            "card \"Island\" as $payment { owner = A; controller = A; zone = battlefield; }",
        )
        .replace("colored black 1", "colored blue 1");
    let cleanup = actions(
        &cleanup,
        "B activate $watchdog ability printed 2 targeting $target; checkpoint; B pass priority; A pass priority; A cast @destroy as $destroy targeting $target;",
    );
    facts(
        &run(&cleanup, CaseCategory::Legal),
        &[
            "$watchdog.zone = B.graveyard;",
            "$target.zone = B.graveyard;",
        ],
    );
}
