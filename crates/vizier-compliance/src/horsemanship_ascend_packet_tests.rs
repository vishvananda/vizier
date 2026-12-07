//! Counterexamples use the assigned cards' canonical Oracle sources.
use std::fmt::Write as _;

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const HARE: &str = include_str!("testdata/riding-red-hare-mutation.mtg");
const MYSTIC: &str = include_str!("../../../compliance/cases/sets/PTK/taoist-mystic.mtg");
const WIND: &str = include_str!("../../../compliance/cases/sets/PTK/borrowing-the-east-wind.mtg");
const QUAKE: &str = include_str!("../../../compliance/cases/sets/PTK/rolling-earthquake.mtg");
const PLANS: &str = include_str!("../../../compliance/cases/sets/DGM/pilfered-plans.mtg");
const SENTRY: &str = include_str!("../../../compliance/cases/sets/RIX/snubhorn-sentry.mtg");
const SWASH: &str = include_str!("../../../compliance/cases/sets/RIX/storm-fleet-swashbuckler.mtg");
const ASPIRANT: &str = include_str!("../../../compliance/cases/sets/RIX/skymarcher-aspirant.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {actions} }}")
}

fn run(source: &str, name: &str, legal: bool) -> String {
    let parsed = parse_input(source, "horsemanship-ascend-counterexample.mtg").unwrap();
    let compiler = CasePackCompiler::for_named_cards(&[
        name,
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Shu Cavalry",
        "Grizzly Bears",
    ])
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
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
                }),
            "{:?}",
            result.report
        );
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(source: &str, name: &str, expected: &[&str]) {
    let output = run(source, name, true);
    for fact in expected {
        assert!(output.contains(fact), "missing {fact}\n{output}");
    }
}

pub(crate) fn riding_red_hare_requires_mounted_blockers_and_grants_both_stats() {
    let source = HARE.replace("definitions {", "definitions {\n card @blocker { name = \"Generic Horse Grant Blocker\"; types = [creature]; power = 4; toughness = 4; abilities { keyword horsemanship; } }")
        .replace("state {", "state {\n card @blocker as $blocker { owner = B; controller = B; zone = battlefield; }")
        .replace("B block [];", "B block [$blocker -> $target];");
    facts(
        &source,
        "Riding Red Hare",
        &[
            "$target.power = 5;",
            "$target.toughness = 5;",
            "$target.damage = 4;",
            "$target.zone = battlefield;",
            "$blocker.zone = B.graveyard;",
            "B.life = 20;",
        ],
    );
    for ability in ["", "keyword flying;", "keyword reach;"] {
        run(
            &source.replace("keyword horsemanship;", ability),
            "Riding Red Hare",
            false,
        );
    }
}

pub(crate) fn riding_red_hare_expires_and_does_not_follow_a_returned_target() {
    let source = HARE.replace("definitions {", "definitions {\n card @blocker { name = \"Generic Expiration Blocker\"; types = [creature]; power = 0; toughness = 10; }\n card @remove { name = \"Generic Departure\"; types = [instant]; oracle_text = \"Destroy target creature.\"; }\n card @return { name = \"Generic Reentry\"; types = [instant]; oracle_text = \"Return target creature card from your graveyard to the battlefield.\"; }")
        .replace("state {", "state {\n card @blocker as $blocker { owner = A; controller = A; zone = battlefield; }\n card \"Island\" as $draw { owner = B; zone = library; }")
        .replace("owner = A;\n    controller = A;", "owner = B;\n    controller = B;");
    let expired = source
        .replace("phase = precombat_main", "phase = postcombat_main")
        .replace("upcoming = [A, B]", "upcoming = [B, A]");
    let expired = with_actions(
        &expired,
        "A cast $hare targeting $target; checkpoint; A pass priority; B pass priority; A pass priority; B pass priority; B attack [$target] at A hold; A block [$blocker -> $target];",
    );
    facts(
        &expired,
        "Riding Red Hare",
        &[
            "$target.power = 2;",
            "$target.toughness = 2;",
            "$blocker.damage = 2;",
            "A.life = 20;",
        ],
    );
    // Grant and resolve, then change incarnation without waiting for cleanup.
    let returned = with_actions(
        &source,
        "A cast $hare targeting $target; A cast @remove as $remove targeting $target; A pass priority; B cast @return as $return targeting $target; checkpoint;",
    );
    facts(
        &returned,
        "Riding Red Hare",
        &[
            "$target.power = 2;",
            "$target.toughness = 2;",
            "$target.zone = battlefield;",
        ],
    );
    // Returning the departed target cannot rescue an unresolved grant either.
    let fizzled = with_actions(
        &source,
        "A cast $hare targeting $target hold; A pass priority; B cast @remove as $remove targeting $target; A pass priority; B cast @return as $return targeting $target; A pass priority; B pass priority;",
    );
    facts(
        &fizzled,
        "Riding Red Hare",
        &[
            "$target.power = 2;",
            "$target.toughness = 2;",
            "$hare.zone = A.graveyard;",
            "stack.objects = [];",
        ],
    );
}

pub(crate) fn taoist_mystic_allows_ground_blockers_but_rejects_mounted_ones() {
    run(MYSTIC, "Taoist Mystic", false);
    facts(
        &MYSTIC.replace("\"Shu Cavalry\"", "\"Grizzly Bears\""),
        "Taoist Mystic",
        &[
            "$mystic.zone = B.graveyard;",
            "$horse.zone = A.graveyard;",
            "A.life = 20;",
        ],
    );
}

pub(crate) fn mass_damage_uses_chosen_x_and_the_correct_keyword_filter() {
    for (source, name, alias, selected, excluded) in [
        (
            WIND,
            "Borrowing the East Wind",
            "$wind",
            "$horse",
            "$ground",
        ),
        (QUAKE, "Rolling Earthquake", "$quake", "$ground", "$horse"),
    ] {
        let one = source.replace("variable x = 3", "variable x = 1");
        facts(
            &one,
            name,
            &[
                "A.life = 19;",
                "B.life = 19;",
                &format!("{selected}.damage = 1;"),
                &format!("{excluded}.damage = 0;"),
                &format!("{alias}.zone = A.graveyard;"),
            ],
        );
        let zero = source.replace("variable x = 3", "variable x = 0");
        facts(
            &zero,
            name,
            &[
                "A.life = 20;",
                "B.life = 20;",
                "$horse.damage = 0;",
                "$ground.damage = 0;",
                "$own_horse.damage = 0;",
                "$own_ground.damage = 0;",
                "$flyer.damage = 0;",
            ],
        );
    }
}

pub(crate) fn pilfered_plans_can_target_its_caster_and_mills_before_drawing() {
    let source = PLANS
        .replace("    card \"Forest\" as $a_three;", "    card \"Forest\" as $a_three;\n    card \"Swamp\" as $a_four;\n    card \"Plains\" as $a_five;")
        .replace("target_group 1 = [B]", "target_group 1 = [A]");
    facts(
        &source,
        "Pilfered Plans",
        &[
            "$a_five.zone = A.graveyard;",
            "$a_four.zone = A.graveyard;",
            "$a_three.zone = A.hand;",
            "$a_two.zone = A.hand;",
            "$a_one.zone = A.library;",
            "$b_two.zone = B.library;",
            "$b_three.zone = B.library;",
            "$plans.zone = A.graveyard;",
        ],
    );
}

pub(crate) fn ascend_bonuses_require_ten_controlled_permanents_and_persist_below_ten() {
    facts(
        SENTRY,
        "Snubhorn Sentry",
        &[
            "$sentry.power = 3;",
            "$sentry.toughness = 3;",
            "$unblessed.power = 0;",
            "$p9.zone = A.graveyard;",
        ],
    );
    let ninth = "  card \"Plains\" as $p8 { owner = A; controller = A; zone = battlefield; }\n";
    facts(
        &SENTRY.replace(ninth, ""),
        "Snubhorn Sentry",
        &["$sentry.power = 0;", "$sentry.toughness = 3;"],
    );
    facts(
        &SWASH.replace(ninth, ""),
        "Storm Fleet Swashbuckler",
        &["$blocker.zone = battlefield;", "$blocker.damage = 2;"],
    );
    facts(
        &ASPIRANT.replace(ninth, ""),
        "Skymarcher Aspirant",
        &[
            "$ground.zone = B.graveyard;",
            "$aspirant.zone = A.graveyard;",
        ],
    );
    run(ASPIRANT, "Skymarcher Aspirant", false);
    facts(
        SWASH,
        "Storm Fleet Swashbuckler",
        &[
            "$blocker.zone = B.graveyard;",
            "$swashbuckler.zone = battlefield;",
        ],
    );
}

#[test]
fn printed_relic_requires_blessing_before_paying_and_draws_after_life_gain() {
    let oracle = serde_json::from_value(serde_json::json!({
        "oracle_id":"48b84b58-1a06-4bb4-be1f-ad3ca69e66dc",
        "name":"Orazca Relic", "layout":"normal", "mana_cost":"{3}",
        "type_line":"Artifact", "colors":[], "color_identity":[], "keywords":["Ascend"],
        "oracle_text":"Ascend (If you control ten or more permanents, you get the city's blessing for the rest of the game.)\n{T}: Add {C}.\n{T}, Sacrifice this artifact: You gain 3 life and draw a card. Activate only if you have the city's blessing."
    })).unwrap();
    let mut props = String::new();
    for i in 0..8 {
        writeln!(
            props,
            "card \"Urza's Bauble\" as $prop{i} {{ owner = A; controller = A; zone = battlefield; }}"
        )
        .unwrap();
    }
    let setup = format!(
        r#"compliance = 3;
id = "foundation.ascend.printed_relic_probe";
case = "Printed Relic checks the blessing before paying its costs";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {{
  card "Orazca Relic" as $subject {{ owner = A; controller = A; zone = battlefield; }}
  zone A.library bottom_to_top {{ card "Forest" as $draw; }}
  {props}
}}
"#
    );
    let legal = format!(
        "{setup}actions {{ A cast \"Urza's Bauble\" as $tenth; A activate $subject ability printed 3; }}\n"
    );
    let illegal = format!("{setup}actions {{ A activate $subject ability printed 3; }}\n");
    let sources = [legal.as_bytes(), illegal.as_bytes()];
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &[oracle]).unwrap();
    for (source, expected) in [(legal.as_bytes(), 0), (illegal.as_bytes(), 1)] {
        let native = run(source, "relic.mtg", crate::ExecutionPath::Native);
        let recipient = run(source, "relic.mtg", crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            expected,
            "{}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            expected,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected == 0 {
            assert_eq!(native.output, recipient.output);
            let output = String::from_utf8(native.output).unwrap();
            for fact in [
                "A.life = 23;",
                "$draw.zone = A.hand;",
                "$subject.zone = A.graveyard;",
            ] {
                assert!(
                    output.lines().any(|line| line == fact),
                    "missing {fact}: {output}"
                );
            }
        }
    }
}

#[test]
fn hypothetical_artifact_ascend_keeps_exact_type_and_controller_probe() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "artifact Ascend type and controller",
        include_bytes!("testdata/ascend-artifact-permanent-original.mtg"),
        include_str!("testdata/ascend-artifact-permanent-original.check"),
    )]);
}

// Draft: the printed Ascend cards are supplied from their full pinned Oracle
// sources. The targeted local control isolates fizzling before Ascend.
#[test]
fn printed_ascend_branches_and_target_fizzle_agree_through_both_recipients() {
    let cases: &[(&str, &[u8], &str)] = &[
        (
            "pride-nine",
            include_bytes!("testdata/printed-ascend/pride-9.mtg"),
            include_str!("testdata/printed-ascend/pride-9.check"),
        ),
        (
            "pride-ten",
            include_bytes!("testdata/printed-ascend/pride-10.mtg"),
            include_str!("testdata/printed-ascend/pride-10.check"),
        ),
        (
            "secrets-nine",
            include_bytes!("testdata/printed-ascend/secrets-9.mtg"),
            include_str!("testdata/printed-ascend/secrets-9.check"),
        ),
        (
            "secrets-ten",
            include_bytes!("testdata/printed-ascend/secrets-10.mtg"),
            include_str!("testdata/printed-ascend/secrets-10.check"),
        ),
        (
            "target-fizzle",
            include_bytes!("testdata/printed-ascend/target-fizzle.mtg"),
            include_str!("testdata/printed-ascend/target-fizzle.check"),
        ),
        (
            "target-legal",
            include_bytes!("testdata/printed-ascend/target-legal.mtg"),
            include_str!("testdata/printed-ascend/target-legal.check"),
        ),
    ];
    let oracle: Vec<vizier_content_magic::CardSource> = [
        include_str!("testdata/printed-ascend/pride.json"),
        include_str!("testdata/printed-ascend/secrets.json"),
    ]
    .into_iter()
    .map(|text| serde_json::from_str(text).unwrap())
    .collect();
    let inputs: Vec<_> = cases.iter().map(|(_, source, _)| *source).collect();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&inputs, &oracle).unwrap();
    for &(name, source, check) in cases {
        let native = run(source, name, crate::ExecutionPath::Native);
        let rooted = std::str::from_utf8(source).unwrap().replacen(
            "tags = [",
            "tags = [\"boundary:recipient-root-order\", ",
            1,
        );
        let recipient = run(rooted.as_bytes(), name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{name}");
        let output = std::str::from_utf8(&native.output).unwrap();
        for fact in check.lines().skip(1).filter(|line| !line.trim().is_empty()) {
            assert!(
                crate::player_view_retained_cost_tests::private_fact_matches(output, fact),
                "{name}: missing {fact}: {output}"
            );
        }
    }
}

#[test]
fn printed_ascend_public_cases_preserve_independent_recipient_roots() {
    let cases: &[(&str, &[u8], &str)] = &[
        (
            "pride-earned-nine",
            include_bytes!("../../../compliance/cases/sets/RIX/pride-of-conquerors.mtg"),
            include_str!("../../../compliance/cases/sets/RIX/pride-of-conquerors.check"),
        ),
        (
            "instant-resolution",
            include_bytes!("../../../compliance/cases/foundation/ascend/instant-resolution.mtg"),
            include_str!("../../../compliance/cases/foundation/ascend/instant-resolution.check"),
        ),
        (
            "sorcery-resolution",
            include_bytes!("../../../compliance/cases/foundation/ascend/sorcery-resolution.mtg"),
            include_str!("../../../compliance/cases/foundation/ascend/sorcery-resolution.check"),
        ),
        (
            "spell-nine-near-miss",
            include_bytes!("../../../compliance/cases/foundation/ascend/spell-nine-near-miss.mtg"),
            include_str!("../../../compliance/cases/foundation/ascend/spell-nine-near-miss.check"),
        ),
    ];
    let oracle: Vec<vizier_content_magic::CardSource> = [
        include_str!("testdata/printed-ascend/pride.json"),
        include_str!("testdata/printed-ascend/secrets.json"),
    ]
    .into_iter()
    .map(|text| serde_json::from_str(text).unwrap())
    .collect();
    let inputs: Vec<_> = cases.iter().map(|(_, source, _)| *source).collect();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&inputs, &oracle).unwrap();
    for &(name, source, check) in cases {
        let native = run(source, name, crate::ExecutionPath::Native);
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{name}");
        let output = std::str::from_utf8(&native.output).unwrap();
        for fact in check.lines().skip(1).filter(|line| !line.trim().is_empty()) {
            assert!(
                crate::player_view_retained_cost_tests::private_fact_matches(output, fact),
                "{name}: missing {fact}: {output}"
            );
        }
    }
}

#[test]
fn ascend_original_life_gain_cases_remain_exact_and_paired() {
    let compiler =
        crate::CasePackCompiler::for_named_cards(&["Urza's Bauble", "Maze of Ith"]).unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/printed-ascend/original-instant-resolution.mtg"),
            include_str!("testdata/printed-ascend/original-instant-resolution.check"),
        ),
        (
            include_str!("testdata/printed-ascend/original-sorcery-resolution.mtg"),
            include_str!("testdata/printed-ascend/original-sorcery-resolution.check"),
        ),
        (
            include_str!("testdata/printed-ascend/original-spell-nine-near-miss.mtg"),
            include_str!("testdata/printed-ascend/original-spell-nine-near-miss.check"),
        ),
    ] {
        crate::commander_foundation_tests::run_using(&compiler, source, expected);
        let rooted = source.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
        crate::commander_foundation_tests::run_using(&compiler, &rooted, expected);
    }
}
