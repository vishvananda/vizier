//! These eight set cases compose existing bestow, attached-characteristic,
//! relative-power, transform, myriad and combat-trigger owners. They add no
//! IR shape or recipient mapping. The canonical cases and counterexamples
//! below cover positive/negative payments, attachment departure, block legality,
//! optional copies and damage triggers. `PlayerView` admission remains unverified
//! pending a source-bound report from the unified integration checkout.
//! Reused owners include `compiler_bestow`, `compiler_equip`,
//! `compiler_static::attached_characteristics` and `compiler_activated_transform`.
//! Paired foundation proof includes `foundation.bestow.attaches` /
//! `foundation.bestow.noncreature_target`, `foundation.effects.equip_attaches_and_buffs` /
//! `foundation.effects.equip_rejects_stack_timing`,
//! `foundation.combat.relative_power_equal` / `foundation.combat.relative_power_below`,
//! and `foundation.myriad.player_copy` / `foundation.myriad.decline_copy`.
//! Oracle compilation now requires an intrinsic origin for imported grantable
//! keyword hints, including each face's membership. The existing static keyword
//! renderer uses the same comma list for attached bonuses and grants. Compiler
//! roundtrip counterexamples live in `compiler_keyword_order_tests`.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const CHROMANTICORE: &str = include_str!("../../../compliance/cases/sets/BNG/chromanticore.mtg");
const HOWLER: &str =
    include_str!("../../../compliance/cases/sets/EMN/shrill-howler-howling-chorus.mtg");
const TRIAD: &str = include_str!("../../../compliance/cases/sets/TDC/goldlust-triad.mtg");
const SWORD: &str = include_str!("../../../compliance/cases/sets/M11/sword-of-vengeance.mtg");
const MASK: &str = include_str!("../../../compliance/cases/sets/RAV/peregrine-mask.mtg");
const CHARIOT: &str = include_str!("../../../compliance/cases/sets/JOU/chariot-of-victory.mtg");
const CLOAK: &str = include_str!("../../../compliance/cases/sets/SOI/haunted-cloak.mtg");
const FAVOR: &str = include_str!("../../../compliance/cases/sets/CON/asha-s-favor.mtg");

fn session() -> impl FnMut(&str, &str, bool) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Chromanticore",
            "Armored Warhorse",
            "Cloud Djinn",
            "Dark Banishing",
            "Shrill Howler // Howling Chorus",
            "Goldlust Triad",
            "Cloud Elemental",
            "Sword of Vengeance",
            "Peregrine Mask",
            "Chariot of Victory",
            "Haunted Cloak",
            "Asha's Favor",
            "Trained Armodon",
            "Hoverguard Observer",
            "Demystify",
            "Urza's Bauble",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .expect("assigned Oracle cards")
    });
    let mut packs = std::collections::BTreeMap::new();
    move |source, actions, legal| {
        let source = format!(
            "{}actions {{ {actions} }}",
            source.split_once("actions {").unwrap().0
        );
        let parsed = parse_input(&source, "combat-attachment-review.mtg").expect("parse");
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).expect("compile"))
            .clone();
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let executed = execute_fixture(build_fixture(&input, pack).expect("fixture"), &input)
            .expect("execute");
        assert_eq!(
            executed.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{actions}: {:?}",
            executed.report
        );
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
        let preceding = input.actions.len() - usize::from(!legal);
        assert!(
            executed.report.outcomes[..preceding]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                ))
        );
        if legal {
            assert!(executed.report.replay_checked);
            serialize_observation(&observe(&executed, &input).expect("observe")).expect("facts")
        } else {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
            String::new()
        }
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

fn actions(source: &str) -> &str {
    source
        .split_once("actions {")
        .unwrap()
        .1
        .trim()
        .trim_end_matches('}')
}

pub(crate) fn equipment_costs_targets_timing_and_haste_are_enforced() {
    let mut run = session();
    for (source, alias, cost, available_colorless, target_name) in [
        (SWORD, "sword", 3, 4, "Balduvian Bears"),
        (MASK, "mask", 2, 2, "Balduvian Bears"),
        (CHARIOT, "chariot", 1, 3, "Barony Vampire"),
        (CLOAK, "cloak", 1, 3, "Barony Vampire"),
    ] {
        let cast = if alias == "mask" {
            ""
        } else {
            "A cast $target;"
        };
        let activate = format!("A activate ${alias} ability printed 2 targeting $target;");
        let equip = format!("{cast} {activate}");
        run(source, &equip, true);
        run(
            &source.replace(
                &format!("colorless: {available_colorless}"),
                &format!("colorless: {}", available_colorless - 1),
            ),
            &equip,
            false,
        );
        run(
            source,
            &equip.replace("targeting $target", &format!("targeting ${alias}")),
            false,
        );
        let opponent = source.replace(
            "  mana A =",
            &format!(
                "  card \"{target_name}\" as $opponent {{ owner = B; controller = B; zone = battlefield; }}\n  mana A ="
            ),
        );
        run(&opponent, &activate.replace("$target", "$opponent"), false);
        run(
            source,
            &format!("{cast} A attack [] at B hold; {activate}"),
            false,
        );
        let extra_mana = source.replace(
            &format!("colorless: {available_colorless}"),
            &format!("colorless: {}", available_colorless + cost),
        );
        run(
            &extra_mana,
            &format!("{cast} {} {activate}", activate.replace(';', " hold;")),
            false,
        );
        if alias != "mask" {
            run(
                source,
                &format!("{cast} A attack [$target] at B hold;"),
                false,
            );
        }
    }
}

pub(crate) fn mask_defender_and_attachment_movement_are_not_global() {
    let mut run = session();
    let equip = "A activate $mask ability printed 2 targeting $target;";
    run(
        MASK,
        &format!("{equip} A attack [$target] at B hold;"),
        false,
    );
    run(MASK, "A attack [$target] at B hold;", true);
    for (
        source,
        alias,
        available_colorless,
        repeated_colorless,
        base_power,
        buffed_power,
        target_name,
    ) in [
        (SWORD, "sword", 4, 10, 2, 4, "Balduvian Bears"),
        (MASK, "mask", 2, 6, 2, 2, "Balduvian Bears"),
        (CHARIOT, "chariot", 3, 5, 3, 3, "Barony Vampire"),
        (CLOAK, "cloak", 3, 5, 3, 3, "Barony Vampire"),
    ] {
        let source = source
            .replace(
                &format!("colorless: {available_colorless}"),
                &format!("colorless: {repeated_colorless}"),
            )
            .replace(
                "  mana A =",
                &format!(
                    "  card \"{target_name}\" as $other {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}\n  mana A ="
                ),
            );
        let equip = format!("A activate ${alias} ability printed 2 targeting $target;");
        let cast = if alias == "mask" {
            ""
        } else {
            "A cast $target;"
        };
        let moved = format!(
            "{cast} {equip} {equip} A activate ${alias} ability printed 2 targeting $other;"
        );
        facts(
            &run(&source, &moved, true),
            &[
                &format!("$target.power = {base_power};"),
                &format!("$other.power = {buffed_power};"),
            ],
        );
        run(
            &source,
            &format!("{moved} A attack [$target] at B hold;"),
            alias == "mask",
        );
        if alias == "mask" {
            run(
                &source,
                &format!("{moved} A attack [$other] at B hold;"),
                false,
            );
        }
    }
}

pub(crate) fn bestow_modes_payment_and_host_departure_preserve_creature_identity() {
    let mut run = session();
    let bestow =
        "A cast $bestow choosing { mode_group 1 = [mode 2]; target_group 1 = [$target]; };";
    facts(
        &run(CHROMANTICORE, bestow, true),
        &[
            "$bestow.card_types = [\"Enchantment\"];",
            "$bestow.subtypes = [\"Aura\"];",
            "$target.power = 6;",
            "$target.toughness = 7;",
            "$creature.power = 4;",
        ],
    );
    facts(
        &run(
            &CHROMANTICORE.replace(", colorless: 2", ""),
            "A cast $bestow choosing { mode_group 1 = [mode 1]; };",
            true,
        ),
        &[
            "$bestow.card_types = [\"Creature\", \"Enchantment\"];",
            "$bestow.subtypes = [\"Manticore\"];",
            "$bestow.power = 4;",
            "$bestow.toughness = 4;",
            "$target.power = 2;",
        ],
    );
    run(&CHROMANTICORE.replace(", colorless: 2", ""), bestow, false);
    run(
        &CHROMANTICORE
            .replace("white: 1", "white: 0")
            .replace("red: 1", "red: 2"),
        bestow,
        false,
    );
    let source = CHROMANTICORE
        .replace("black: 1", "black: 2")
        .replace("colorless: 2", "colorless: 4");
    facts(
        &run(
            &source,
            &format!(r#"{bestow} A cast "Dark Banishing" as $destroy targeting $target;"#),
            true,
        ),
        &[
            "$target.zone = A.graveyard;",
            "$bestow.zone = battlefield;",
            "$bestow.card_types = [\"Creature\", \"Enchantment\"];",
            "$bestow.subtypes = [\"Manticore\"];",
            "$bestow.power = 4;",
            "$bestow.toughness = 4;",
        ],
    );
}

pub(crate) fn aura_flying_and_first_strike_depend_on_the_attachment() {
    let mut run = session();
    run(FAVOR, actions(FAVOR), true);
    run(
        FAVOR,
        "A attack [$target] at B hold; B block [$blocker -> $target];",
        false,
    );
    let source = FAVOR.replace("white: 1", "white: 2");
    let removed = r#"A cast $favor as $aura targeting $target; A cast "Demystify" as $destroy targeting $favor;"#;
    facts(
        &run(&source, removed, true),
        &["$favor.zone = A.graveyard;", "$target.power = 3;"],
    );
    run(
        &source,
        &format!("{removed} A attack [$target] at B hold; B block [$blocker -> $target];"),
        false,
    );
    let ground = FAVOR.replace("Hoverguard Observer", "Trained Armodon");
    facts(
        &run(
            &ground,
            "A attack [$target] at B hold; B block [$blocker -> $target];",
            true,
        ),
        &[
            "$target.zone = A.graveyard;",
            "$blocker.zone = B.graveyard;",
        ],
    );
    let artifact = FAVOR.replace(
        "state {",
        r#"state { card "Urza's Bauble" as $artifact { owner = A; controller = A; zone = battlefield; }"#,
    );
    run(&artifact, "A cast $favor targeting $artifact;", false);
    run(
        &FAVOR.replace("colorless: 2", "colorless: 1"),
        "A cast $favor targeting $target;",
        false,
    );
}

pub(crate) fn both_howler_faces_compare_current_power_and_only_chorus_makes_tokens() {
    let mut run = session();
    let source = HOWLER.replace("state {", "definitions { card @blocker { name = \"Generic Howler Blocker\"; types = [creature]; power = 2; toughness = 7; } }\nstate {")
        .replace("  mana A =", "  card @blocker as $blocker { owner = B; controller = B; zone = battlefield; }\n  mana A =");
    for transform in ["", "A activate $howler ability printed 2;"] {
        let combat =
            format!("{transform} A attack [$howler] at B hold; B block [$blocker -> $howler];");
        run(&source, &combat, false);
        for power in [3, 4] {
            facts(
                &run(
                    &source.replace("power = 2;", &format!("power = {power};")),
                    &combat,
                    true,
                ),
                &["B.life = 20;", "$blocker.damage = 3;"],
            );
        }
        let equal = source.replace("power = 2;", "power = 3;");
        let larger_attacker = equal.replace("zone = battlefield; controlled_since = before_current_turn;", "zone = battlefield; controlled_since = before_current_turn; counters = {\"+1/+1\": 1};");
        run(&larger_attacker, &combat, false);
        let larger_blocker = source.replace("card @blocker as $blocker { owner = B; controller = B; zone = battlefield; }", "card @blocker as $blocker { owner = B; controller = B; zone = battlefield; counters = {\"+1/+1\": 1}; }");
        run(&larger_blocker, &combat, true);
    }
    facts(
        &run(HOWLER, "A attack [$howler] at B;", true),
        &[
            "$howler.name = \"Shrill Howler\";",
            "B.life = 17;",
            "battlefield.objects = [$howler];",
        ],
    );
    run(
        &HOWLER.replace("colorless: 5", "colorless: 4"),
        "A activate $howler ability printed 2;",
        false,
    );
    run(
        HOWLER,
        "A activate $howler ability printed 2; A activate $howler ability printed 2;",
        false,
    );
}

#[test]
fn myriad_choices_copy_keywords_and_trigger_only_on_player_combat_damage() {
    let mut run = session();
    let prefix = "A attack [$triad] at B; A choose for $triad choice 0 = C; A choose for $triad choice 1 = [];";
    facts(
        &run(TRIAD, prefix, true),
        &[
            "$created_token_1.name = \"Goldlust Triad\";",
            "$created_token_1.tapped = true;",
            "$created_token_1.power = 4;",
            "$created_token_1.toughness = 3;",
            "C.life = 20;",
        ],
    );
    let declined = "A attack [$triad] at B; A choose for $triad choice 0 = []; A choose for $triad choice 1 = []; B block [$blocker -> $triad];";
    facts(
        &run(TRIAD, declined, true),
        &[
            "C.life = 20;",
            "D.life = 20;",
            "battlefield.objects = [$blocker, $triad];",
        ],
    );
    let other = "A attack [$triad] at B; A choose for $triad choice 0 = []; A choose for $triad choice 1 = D; B block [$blocker -> $triad];";
    facts(
        &run(TRIAD, other, true),
        &[
            "C.life = 20;",
            "D.life = 16;",
            "$created_token_1.name = \"Treasure Token\";",
            "battlefield.objects = [$blocker, $created_token_1, $triad];",
        ],
    );
}
