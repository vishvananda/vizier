//! Target counterexamples execute the assigned catalog cards' Oracle programs.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const CANOPY: &str = include_str!("../../../compliance/cases/sets/XLN/crushing-canopy.mtg");
const RAY: &str = include_str!("../../../compliance/cases/sets/RIX/cleansing-ray.mtg");
const PARCH: &str = include_str!("testdata/parch-legacy.mtg");
const BONFIRE: &str = include_str!("../../../compliance/cases/sets/LRW/consuming-bonfire.mtg");
const BONFIRE_TYPE_PROBE: &str = include_str!("testdata/consuming-bonfire-type-probe.mtg");
const BETRAYAL: &str = include_str!("../../../compliance/cases/sets/THS/dark-betrayal.mtg");
const GLARE: &str = include_str!("../../../compliance/cases/sets/OGW/immolating-glare.mtg");
const SHOT: &str = include_str!("../../../compliance/cases/sets/KTK/kill-shot.mtg");
const REBUKE: &str = include_str!("../../../compliance/cases/sets/ISD/rebuke.mtg");

fn session(names: &[&str]) -> impl FnMut(&str, &str, bool) -> String {
    let names = names
        .iter()
        .copied()
        .chain(["Plains", "Island", "Swamp", "Mountain", "Forest"])
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).expect("Oracle cards");
    let mut packs = std::collections::BTreeMap::new();
    move |source, actions, legal| {
        let header = source.split_once("actions {").expect("canonical case").0;
        let source = format!("{header}actions {{ {actions} }}");
        let parsed = parse_input(&source, "target-counterexample.mtg").expect("parse");
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).expect("compile"))
            .clone();
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let result = execute_fixture(fixture, &input).expect("execute");
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{actions}: {:?}",
            result.report.diagnostic
        );
        // Only the attempted cast may be rejected, never the combat setup.
        let outcomes = &result.report.outcomes;
        assert!(!outcomes.is_empty());
        assert!(
            outcomes[..outcomes.len() - 1]
                .iter()
                .all(|outcome| outcome.result() == ActionResult::Committed)
        );
        assert_eq!(
            outcomes.last().unwrap().result(),
            if legal {
                ActionResult::Committed
            } else {
                ActionResult::Rejected
            }
        );
        if legal {
            assert!(result.report.replay_checked);
            serialize_observation(&observe(&result, &input).expect("observe"))
                .expect("observation text")
        } else {
            String::new()
        }
    }
}

fn modal_cards_enforce_selected_target_and_exactly_one_mode() {
    let mut run = session(&[
        "Crushing Canopy",
        "Cleansing Ray",
        "Parch",
        "Consuming Bonfire",
        "Frostburn Weird",
        "Lignify",
    ]);
    for (source, spell, mode, targets) in [
        (
            CANOPY,
            "$flying_spell",
            1,
            vec![
                ("$flying", true),
                ("$ground", false),
                ("$enchantment", false),
                ("B", false),
            ],
        ),
        (
            CANOPY,
            "$enchantment_spell",
            2,
            vec![("$enchantment", true), ("$flying", false), ("B", false)],
        ),
        (
            RAY,
            "$vampire_spell",
            1,
            vec![
                ("$vampire", true),
                ("$kindred", true),
                ("$other", false),
                ("$enchantment", false),
                ("B", false),
            ],
        ),
        (
            RAY,
            "$enchantment_spell",
            2,
            vec![("$enchantment", true), ("$vampire", false), ("B", false)],
        ),
        (
            PARCH,
            "$any_spell",
            1,
            vec![
                ("B", true),
                ("A", true),
                ("$nonblue", true),
                ("$walker", true),
                ("$any_spell", false),
            ],
        ),
        (
            PARCH,
            "$blue_spell",
            2,
            vec![
                ("$blue", true),
                ("$nonblue", false),
                ("$walker", false),
                ("B", false),
            ],
        ),
        (
            BONFIRE,
            "$non_elemental_spell",
            1,
            vec![
                ("$non_elemental", true),
                ("$treefolk", true),
                ("$elemental", false),
                ("$mixed", false),
                ("B", false),
            ],
        ),
        (
            BONFIRE,
            "$treefolk_spell",
            2,
            vec![
                ("$treefolk", true),
                ("$mixed", true),
                ("$non_elemental", false),
                ("$elemental", false),
                ("B", false),
            ],
        ),
    ] {
        for (target, legal) in targets {
            run(
                source,
                &format!(
                    "A cast {spell} choosing {{ mode_group 1 = [mode {mode}]; target_group 1 = [{target}]; }};"
                ),
                legal,
            );
        }
    }
    for (source, spell, first, second) in [
        (CANOPY, "$flying_spell", "$flying", "$enchantment"),
        (RAY, "$vampire_spell", "$vampire", "$enchantment"),
        (PARCH, "$any_spell", "B", "$blue"),
        (
            BONFIRE,
            "$non_elemental_spell",
            "$non_elemental",
            "$treefolk",
        ),
    ] {
        run(
            source,
            &format!("A cast {spell} choosing {{ mode_group 1 = []; }};"),
            false,
        );
        run(
            source,
            &format!(
                "A cast {spell} choosing {{ mode_group 1 = [mode 1, mode 2]; target_group 1 = [{first}]; target_group 2 = [{second}]; }};"
            ),
            false,
        );
    }
    // Required color means containing that color, including multicolored creatures.
    run(
        &PARCH.replace("card @blue as $blue", "card \"Frostburn Weird\" as $blue"),
        "A cast $blue_spell choosing { mode_group 1 = [mode 2]; target_group 1 = [$blue]; };",
        true,
    );
    // The printed Jace Beleren is already blue; its planeswalker type is
    // the reason the blue-creature mode must reject it.
    run(
        PARCH,
        "A cast $blue_spell choosing { mode_group 1 = [mode 2]; target_group 1 = [$walker]; };",
        false,
    );
    run(
        &BONFIRE
            .replace("mana A = { red: 15 };", "mana A = { red: 15, green: 1 };")
            .replace("\"Indomitable Ancients\"", "\"Lignify\"")
            .replace(
                "as $treefolk { owner = B; controller = B; zone = battlefield; }",
                "as $treefolk { owner = A; zone = hand; }",
            ),
        "A cast $treefolk targeting $mixed; A cast $treefolk_spell choosing { mode_group 1 = [mode 2]; target_group 1 = [$treefolk]; };",
        false,
    );
}

fn destroy_cards_reject_nonmatching_colors_and_nonattackers() {
    let mut run = session(&[
        "Dark Betrayal",
        "Immolating Glare",
        "Kill Shot",
        "Rebuke",
        "Tithe Drinker",
        "Onyx Goblet",
    ]);
    for (target, legal) in [
        ("$black", true),
        ("$white", false),
        ("B", false),
        ("$spell", false),
    ] {
        run(
            BETRAYAL,
            &format!("A cast $spell choosing {{ target_group 1 = [{target}]; }};"),
            legal,
        );
    }
    let printed_black = "card \"Bane Alley Blackguard\" as $black";
    assert!(BETRAYAL.contains(printed_black), "printed target anchor");
    let multicolor = BETRAYAL.replace(printed_black, "card \"Tithe Drinker\" as $black");
    let black_artifact = BETRAYAL.replace(printed_black, "card \"Onyx Goblet\" as $black");
    assert_ne!(multicolor, BETRAYAL);
    assert_ne!(black_artifact, BETRAYAL);
    run(
        &multicolor,
        "A cast $spell choosing { target_group 1 = [$black]; };",
        true,
    );
    run(
        &black_artifact,
        "A cast $spell choosing { target_group 1 = [$black]; };",
        false,
    );
    for source in [GLARE, SHOT, REBUKE] {
        for (target, legal) in [("$attacker", true), ("$idle", false), ("B", false)] {
            run(
                source,
                &format!(
                    "B attack [$attacker] at A hold; B pass priority; A cast $spell choosing {{ target_group 1 = [{target}]; }};"
                ),
                legal,
            );
        }
        // Being tapped alone does not make a creature an attacker.
        let idle_anchor = "as $idle {";
        assert!(source.contains(idle_anchor), "printed idle creature anchor");
        let tapped_idle = source.replace(idle_anchor, "as $idle { tapped = true;");
        assert_ne!(tapped_idle, source);
        run(
            &tapped_idle,
            "B attack [$attacker] at A hold; B pass priority; A cast $spell choosing { target_group 1 = [$idle]; };",
            false,
        );
    }
}

fn resolution_rechecks_required_color_and_creature_type() {
    let mut run = session(&["Dark Betrayal", "Parch", "Consuming Bonfire"]);
    for (source, actions, target, spell) in [
        (
            BETRAYAL,
            "A cast $spell targeting $black hold; A pass priority; B cast @setter as $setter targeting $black;",
            "$black",
            "$spell",
        ),
        (
            PARCH,
            "A cast $blue_spell hold choosing { mode_group 1 = [mode 2]; target_group 1 = [$blue]; }; A pass priority; B cast @setter as $setter targeting $blue;",
            "$blue",
            "$blue_spell",
        ),
    ] {
        let setter = "  card @setter { name = \"Generic Red Setter\"; types = [instant]; mana_cost = [colored blue 1]; abilities { spell set_color red; } }";
        let source = if source.contains("definitions {") {
            source.replacen("definitions {", &format!("definitions {{\n{setter}"), 1)
        } else {
            source.replacen(
                "state {",
                &format!("definitions {{\n{setter}\n}}\n\nstate {{"),
                1,
            )
        };
        let source = source.replacen("state {", "state {\n  mana B = { blue: 1 };", 1);
        assert!(source.contains("card @setter {"), "red setter definition");
        let output = run(&source, actions, true);
        assert!(
            output.contains(&format!("{target}.zone = battlefield;")),
            "{output}"
        );
        assert!(
            output.contains(&format!("{target}.damage = 0;")),
            "{output}"
        );
        assert!(
            output.contains(&format!("{spell}.zone = A.graveyard;")),
            "{output}"
        );
    }
    let source = BONFIRE_TYPE_PROBE.replace("subtypes = [treefolk]; power = 2; toughness = 9;",
        "subtypes = [treefolk]; power = 2; toughness = 9; abilities { activated change_characteristics source card_types [artifact] replace_types duration end_of_turn timing any { mana_cost = [generic 1]; } }")
        .replace("state {", "state {\n  mana B = { colorless: 1 };");
    let output = run(
        &source,
        "A cast $treefolk_spell hold choosing { mode_group 1 = [mode 2]; target_group 1 = [$treefolk]; }; A pass priority; B activate $treefolk ability printed 1;",
        true,
    );
    assert!(output.contains("$treefolk.zone = battlefield;"), "{output}");
    assert!(output.contains("$treefolk.damage = 0;"), "{output}");
    assert!(
        output.contains("$treefolk_spell.zone = A.graveyard;"),
        "{output}"
    );
}

pub(crate) fn assert_catalog_target_contracts() {
    modal_cards_enforce_selected_target_and_exactly_one_mode();
    destroy_cards_reject_nonmatching_colors_and_nonattackers();
    resolution_rechecks_required_color_and_creature_type();
}
