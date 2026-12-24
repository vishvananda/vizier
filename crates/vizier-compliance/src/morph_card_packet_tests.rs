//! Recipient impact: existing `compiler_morph`, combat restrictions/capacity,
//! state-trigger, tap, destruction and temporary-pump owners compose unchanged.
//! The eight set cases and selected positive/negative foundations are exercised
//! below through native and wire-round-tripped `PlayerView` action/payment paths.
//! Masking, turn-up, target refusal, payment and cleanup boundaries are observed.
//! Paired proof includes `foundation.casting.morph_face_down`,
//! `foundation.combat.attack_restriction_allows_matching_defender_land`,
//! `foundation.combat.attack_restriction_rejects_missing_defender_land`,
//! `foundation.effects.state_trigger_sacrifices_source_without_subtype`,
//! `foundation.effects.tap_target_activation_taps_creature` and
//! `foundation.effects.activated_knight_pump_rejects_nonknight`.
//! This checkout is covered; unified integration admission remains unverified.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const CRUSHER: &str = include_str!("../../../compliance/cases/sets/ONS/ironfist-crusher.mtg");
const SERPENT: &str = include_str!("../../../compliance/cases/sets/TSP/slipstream-serpent.mtg");
const SLATEBACK: &str = include_str!("../../../compliance/cases/sets/ONS/charging-slateback.mtg");
const WHIPCORDER: &str = include_str!("../../../compliance/cases/sets/ONS/whipcorder.mtg");
const MINER: &str = include_str!("../../../compliance/cases/sets/ONS/dwarven-blastminer.mtg");
const UNDORAK: &str = include_str!("../../../compliance/cases/sets/ONS/snarling-undorak.mtg");
const TASKMASTER: &str = include_str!("../../../compliance/cases/sets/ONS/goblin-taskmaster.mtg");
const CAVERN: &str = include_str!("../../../compliance/cases/sets/FUT/zoetic-cavern.mtg");
const PATHS: [ExecutionPath; 2] = [ExecutionPath::Native, ExecutionPath::PlayerView];

fn run(source: &str, count: usize, expected: CaseCategory, path: ExecutionPath) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Ironfist Crusher",
            "Slipstream Serpent",
            "Charging Slateback",
            "Whipcorder",
            "Dwarven Blastminer",
            "Snarling Undorak",
            "Goblin Taskmaster",
            "Zoetic Cavern",
            "Island",
            "Forest",
            "Mountain",
            "Plains",
            "Swamp",
        ])
        .expect("canonical Oracle compiler")
    });
    let mut parsed = parse_input(source, "morph-card-packet.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed =
        match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path) {
            Ok(executed) => executed,
            Err(error) => {
                assert_eq!(expected, CaseCategory::Illegal, "{error:?}");
                assert_eq!(path, ExecutionPath::PlayerView, "{error:?}");
                assert_eq!(
                    error.kind(),
                    crate::ComplianceErrorKind::RecipientRejected,
                    "{error:?}"
                );
                return String::new();
            }
        };
    assert_eq!(
        executed.report.category, expected,
        "{path:?}: {:?}",
        executed.report
    );
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "earlier rejection: {:?}",
        executed.report
    );
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding]
            .iter()
            .all(|o| matches!(
                o.result(),
                ActionResult::Committed | ActionResult::Suspended
            ))
    );
    if expected == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    } else {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            ActionResult::Rejected
        );
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn mana(source: &str, pool: &str) -> String {
    let (before, rest) = source.split_once("mana A = {").unwrap();
    let (_, after) = rest.split_once("};").unwrap();
    format!("{before}mana A = {{ {pool} }};{after}")
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn every_card_masks_and_restores_characteristics_for_its_exact_morph_cost() {
    for (source, ordinal, pool, power, toughness, types) in [
        (CRUSHER, 2, "colorless: 6, white: 1", 2, 4, "Creature"),
        (SERPENT, 3, "colorless: 8, blue: 1", 6, 6, "Creature"),
        (SLATEBACK, 2, "colorless: 7, red: 1", 4, 3, "Creature"),
        (WHIPCORDER, 2, "colorless: 3, white: 1", 2, 2, "Creature"),
        (MINER, 2, "colorless: 3, red: 1", 1, 1, "Creature"),
        (UNDORAK, 2, "colorless: 4, green: 2", 3, 3, "Creature"),
        (TASKMASTER, 2, "colorless: 3, red: 1", 1, 1, "Creature"),
        (CAVERN, 2, "colorless: 5", 0, 0, "Land"),
    ] {
        let body = format!(
            "A activate $morph ability printed {ordinal}; A activate $morph ability printed {ordinal};"
        );
        let source = actions(&mana(source, pool), &body);
        for path in PATHS {
            facts(
                &run(&source, 1, CaseCategory::Legal, path),
                &[
                    "$morph.zone = battlefield;",
                    "$morph.face_down = true;",
                    "$morph.power = 2;",
                    "$morph.toughness = 2;",
                    "$morph.card_types = [\"Creature\"];",
                    "$morph.colors = [];",
                    "$morph.subtypes = [];",
                    "stack.objects = [];",
                ],
            );
            let revealed = run(&source, 2, CaseCategory::Legal, path);
            facts(
                &revealed,
                &[
                    "$morph.face_down = false;",
                    "$morph.zone = battlefield;",
                    &format!("$morph.card_types = [\"{types}\"];"),
                ],
            );
            if types == "Creature" {
                facts(
                    &revealed,
                    &[
                        &format!("$morph.power = {power};"),
                        &format!("$morph.toughness = {toughness};"),
                    ],
                );
            }
        }
    }
}

pub(crate) fn morph_refuses_insufficient_generic_and_wrong_colored_payment() {
    for (source, ordinal, insufficient, wrong) in [
        (CRUSHER, 2, "colorless: 5, white: 1", "colorless: 7"),
        (SERPENT, 3, "colorless: 7, blue: 1", "colorless: 9"),
        (SLATEBACK, 2, "colorless: 6, red: 1", "colorless: 8"),
        (WHIPCORDER, 2, "colorless: 3", "colorless: 4"),
        (MINER, 2, "colorless: 3", "colorless: 4"),
        (
            UNDORAK,
            2,
            "colorless: 3, green: 2",
            "colorless: 5, green: 1",
        ),
        (TASKMASTER, 2, "colorless: 3", "colorless: 4"),
        (CAVERN, 2, "colorless: 4", "colorless: 3"),
    ] {
        let source = if source == SERPENT {
            // Only the declared pool can pay: tap the other two lands.
            let mut source = source.to_owned();
            for land in ["$a_mountain_1", "$a_wastes_1"] {
                let untapped =
                    format!("as {land} {{ owner = A; controller = A; zone = battlefield; }}");
                assert!(source.contains(&untapped), "missing {land}");
                source = source.replace(
                    &untapped,
                    &format!("as {land} {{ owner = A; controller = A; zone = battlefield; tapped = true; }}"),
                );
            }
            source.replace(
                concat!(
                    "\"Tundra\" as $a_island { owner = A; controller = A; ",
                    "zone = battlefield; }",
                ),
                concat!(
                    "\"Tundra\" as $a_island { owner = A; controller = A; ",
                    "zone = battlefield; tapped = true; }",
                ),
            )
        } else if source == CAVERN {
            source.replace(
                concat!(
                    "\"Zoetic Cavern\" as $source { owner = A; controller = A; ",
                    "zone = battlefield; }",
                ),
                concat!(
                    "\"Zoetic Cavern\" as $source { owner = A; controller = A; ",
                    "zone = battlefield; tapped = true; }",
                ),
            )
        } else {
            source.to_owned()
        };
        let body = format!(
            "A activate $morph ability printed {ordinal}; A activate $morph ability printed {ordinal};"
        );
        let source = source
            .replace(
                "@nonbasic_island as $a_island { owner = A; controller = A; zone = battlefield; }",
                "@nonbasic_island as $a_island { owner = A; controller = A; zone = battlefield; tapped = true; }",
            )
            .replace(
                "\"Zoetic Cavern\" as $source { owner = A; controller = A; zone = battlefield; }",
                "\"Zoetic Cavern\" as $source { owner = A; controller = A; zone = battlefield; tapped = true; }",
            );
        for path in PATHS {
            let underpaid_cast = actions(&mana(&source, "colorless: 2"), &body);
            run(&underpaid_cast, 1, CaseCategory::Illegal, path);
            for pool in [insufficient, wrong] {
                let short = actions(&mana(&source, pool), &body);
                run(&short, 1, CaseCategory::Legal, path);
                run(&short, 2, CaseCategory::Illegal, path);
            }
        }
    }
}

pub(crate) fn tap_activations_refuse_bad_targets_costs_and_summoning_sickness() {
    for (source, alias, target, good, short, wrong) in [
        (
            WHIPCORDER,
            "whipcorder",
            "target",
            "white: 2",
            "",
            "colorless: 2",
        ),
        (
            MINER,
            "blastminer",
            "target",
            "colorless: 4, red: 2",
            "colorless: 1, red: 1",
            "colorless: 6",
        ),
    ] {
        let activate = format!("A activate ${alias} ability printed 1 targeting ${target};");
        for path in PATHS {
            let source = mana(source, good);
            run(&actions(&source, &activate), 1, CaseCategory::Legal, path);
            run(
                &actions(&source, &format!("{activate} {activate}")),
                2,
                CaseCategory::Illegal,
                path,
            );
            let sick = source
                .replacen(
                    "owner = A; controller = A; zone = battlefield;",
                    "owner = A; zone = hand;",
                    1,
                )
                .replace("controlled_since = before_current_turn;", "");
            let sick = mana(
                &sick,
                if alias == "whipcorder" {
                    "white: 3"
                } else {
                    "colorless: 3, red: 2"
                },
            );
            let sick = actions(&sick, &format!("A cast ${alias}; {activate}"));
            run(&sick, 1, CaseCategory::Legal, path);
            run(&sick, 2, CaseCategory::Illegal, path);
            for pool in [short, wrong] {
                run(
                    &actions(&mana(&source, pool), &activate),
                    1,
                    CaseCategory::Illegal,
                    path,
                );
            }
            let bad = if alias == "whipcorder" {
                source.replace(
                    "\"Balduvian Bears\" as $target",
                    "\"Urza's Bauble\" as $target",
                )
            } else {
                source.replace("\"Highland Forest\" as $target", "\"Forest\" as $target")
            };
            run(&actions(&bad, &activate), 1, CaseCategory::Illegal, path);
            let masked = actions(
                &mana(&source, "colorless: 3, white: 1, red: 1"),
                &format!(
                    "A activate $morph ability printed 2; A activate $morph ability printed 1 targeting ${target};"
                ),
            );
            run(&masked, 1, CaseCategory::Legal, path);
            run(&masked, 2, CaseCategory::Illegal, path);
        }
    }
}

pub(crate) fn subtype_pumps_accept_either_controller_stack_and_expire_at_cleanup() {
    for (source, alias, target, subtype, base_power, base_toughness, bonus_toughness) in [
        (UNDORAK, "undorak", "beast", "beast", 2, 2, 2),
        (TASKMASTER, "taskmaster", "goblin", "goblin", 1, 1, 0),
    ] {
        let activate = format!("A activate ${alias} ability printed 1 targeting ${target};");
        let body = format!("{activate} {activate}");
        for path in PATHS {
            facts(
                &run(&actions(source, &body), 2, CaseCategory::Legal, path),
                &[
                    &format!("${target}.power = {};", base_power + 2),
                    &format!(
                        "${target}.toughness = {};",
                        base_toughness + bonus_toughness
                    ),
                ],
            );
            let own = source.replace("owner = B; controller = B;", "owner = A; controller = A;");
            run(&actions(&own, &activate), 1, CaseCategory::Legal, path);
            let bad_subtype = if subtype == "goblin" {
                source.replace("\"Mons's Goblin Raiders\"", "\"Wind Drake\"")
            } else {
                source.replace("\"Ferrovore\"", "\"Wind Drake\"")
            };
            run(
                &actions(&bad_subtype, &activate),
                1,
                CaseCategory::Illegal,
                path,
            );
            let noncreature = if subtype == "goblin" {
                source.replace("\"Mons's Goblin Raiders\"", "\"Urza's Bauble\"")
            } else {
                source.replace("\"Ferrovore\"", "\"Urza's Bauble\"")
            };
            run(
                &actions(&noncreature, &activate),
                1,
                CaseCategory::Illegal,
                path,
            );
            let ending = source.replacen("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }\n  card \"Island\" as $draw { owner = B; zone = library; }", 1);
            let ending = actions(
                &ending,
                &format!("{body} A pass priority; B pass priority;"),
            );
            facts(
                &run(&ending, 4, CaseCategory::Legal, path),
                &[
                    &format!("${target}.power = {base_power};"),
                    &format!("${target}.toughness = {base_toughness};"),
                    "turn.number = 3;",
                    "turn.active_player = B;",
                    "turn.step = upkeep;",
                ],
            );
        }
    }
}

pub(crate) fn serpent_requires_defenders_island_and_ignores_its_printed_rules_face_down() {
    for path in PATHS {
        let attack = actions(SERPENT, "A attack [$sacrifice_trigger] at B hold;");
        run(&attack, 1, CaseCategory::Legal, path);
        let wrong_defender_land = attack.replace(
            "card \"Island\" as $defender_island",
            "card \"Forest\" as $defender_island",
        );
        run(&wrong_defender_land, 1, CaseCategory::Illegal, path);
        let no_island = SERPENT.replace("\"Tundra\"", "\"Forest\"");
        let hidden = actions(&no_island, "A activate $morph ability printed 3;");
        facts(
            &run(&hidden, 1, CaseCategory::Legal, path),
            &["$morph.zone = battlefield;", "$morph.face_down = true;"],
        );
        let revealed = actions(
            &no_island,
            "A activate $morph ability printed 3; A activate $morph ability printed 3;",
        );
        facts(
            &run(&revealed, 2, CaseCategory::Legal, path),
            &["$morph.zone = A.graveyard;"],
        );
    }
}

pub(crate) fn all_canonical_cases_agree_through_player_view() {
    for source in [
        CRUSHER, SERPENT, SLATEBACK, WHIPCORDER, MINER, UNDORAK, TASKMASTER, CAVERN,
    ] {
        run(
            source,
            usize::MAX,
            if source == SLATEBACK {
                CaseCategory::Illegal
            } else {
                CaseCategory::Legal
            },
            ExecutionPath::Native,
        );
    }
    for path in PATHS {
        facts(
            &run(SERPENT, usize::MAX, CaseCategory::Legal, path),
            &[
                "$a_island.zone = A.graveyard;",
                "$sacrifice_trigger.zone = A.graveyard;",
                "$morph.zone = A.graveyard;",
                "$defender_island.zone = battlefield;",
                "stack.objects = [];",
            ],
        );
    }
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("sets/ONS/ironfist-crusher", 0),
        ("sets/TSP/slipstream-serpent", 0),
        ("sets/ONS/charging-slateback", 1),
        ("sets/ONS/whipcorder", 0),
        ("sets/ONS/dwarven-blastminer", 0),
        ("sets/ONS/snarling-undorak", 0),
        ("sets/ONS/goblin-taskmaster", 0),
        ("sets/FUT/zoetic-cavern", 0),
    ]);
}

pub(crate) fn cavern_regains_mana_ability_without_creature_tap_restrictions() {
    let source = actions(
        CAVERN,
        concat!(
            "A activate $morph ability printed 2; A activate $morph ability printed 2; ",
            "A activate $morph ability printed 1; A cast $payment targeting $target hold; ",
            "A payment spend colorless; A payment spend green; A payment commit; ",
            "A cast $cantrip targeting A;",
        ),
    );
    for path in PATHS {
        facts(
            &run(&source, 8, CaseCategory::Legal, path),
            &[
                "$morph.card_types = [\"Land\"];",
                "$morph.tapped = true;",
                "$payment.zone = A.graveyard;",
                "$drawn.zone = A.hand;",
                "$source.tapped = false;",
            ],
        );
        let masked = actions(
            CAVERN,
            "A activate $morph ability printed 2; A activate $morph ability printed 1;",
        );
        run(&masked, 1, CaseCategory::Legal, path);
        run(&masked, 2, CaseCategory::Illegal, path);
        let twice = actions(
            CAVERN,
            "A activate $source ability printed 1; A activate $source ability printed 1;",
        );
        run(&twice, 1, CaseCategory::Legal, path);
        run(&twice, 2, CaseCategory::Illegal, path);
    }
}

pub(crate) fn turn_up_is_a_special_action_during_combat_and_pump_abilities_are_masked() {
    // The turn-up happens after blocks, so four Plains pay it.
    let lands = crate::script_permanents::named("A", "Plains", "a_plains", 1..=4);
    let crusher = CRUSHER.replace("state {", &format!("state {{{lands}"));
    assert_ne!(crusher, CRUSHER);
    let combat = actions(
        &crusher,
        "A activate $morph ability printed 2; A attack [$first] at B hold; B block []; A activate $morph ability printed 2;",
    );
    for path in PATHS {
        facts(
            &run(&combat, 4, CaseCategory::Legal, path),
            &[
                "$morph.face_down = false;",
                "$morph.toughness = 4;",
                "stack.objects = [];",
            ],
        );
        for (source, target) in [(UNDORAK, "beast"), (TASKMASTER, "goblin")] {
            let masked = actions(
                source,
                &format!(
                    "A activate $morph ability printed 2; A activate $morph ability printed 1 targeting ${target};"
                ),
            );
            run(&masked, 1, CaseCategory::Legal, path);
            run(&masked, 2, CaseCategory::Illegal, path);
        }
    }
}
