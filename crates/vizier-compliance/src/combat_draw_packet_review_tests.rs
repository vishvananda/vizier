//! Existing combat-draw, attachment, morph, ninjutsu and myriad owners compose
//! unchanged. The canonical cases and counterexamples exercise their payments,
//! choices, damage predicates and departure boundaries. Recipient admission on
//! a separately pinned unified integration base remains unverified.
//! Compiler owners: `source_combat_may_draw`,
//! `compiler_aura_characteristics::attached_pump_first_strike_trigger`,
//! `compiler_triggers::end_step_source_sacrifice_if_no_attack`, and the existing
//! morph/ninjutsu/myriad keyword owners. Runtime damage, combat, attachment,
//! choice and delayed-exile owners and their recipient mappings are unchanged.
//! Positive/negative rule proof includes
//! `foundation.effects.attached_opponent_optional_draw`,
//! `foundation.effects.end_step_no_attack_aura`,
//! `foundation.combat.fear_allows_black_blocker`,
//! `foundation.combat.fear_rejects_nonartifact_nonblack_blocker`,
//! `foundation.effects.shroud_friendly_spell`,
//! `foundation.effects.shroud_near_miss`,
//! `foundation.combat.ninjutsu_hand_tapped_attacking`,
//! `foundation.combat.ninjutsu_wrong_mana_rejected`,
//! `foundation.myriad.player_copy`, and `foundation.myriad.decline_copy`.
//! Local tests use both recipients with view wire round trips, issued actions,
//! payments and replay at cast, turn-up, combat choice, resolution and departure.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        )
    };
}

const CASES: [(&str, &str); 7] = [
    case!("RIX/see-red"),
    case!("C15/broodbirth-viper"),
    case!("ODY/shadowmage-infiltrator"),
    case!("TSP/ophidian-eye"),
    case!("ONS/hystrodon"),
    case!("BOK/ninja-of-the-deep-hours"),
    case!("MBS/neurok-commando"),
];

fn run(source: &str, expected: CaseCategory, path: ExecutionPath) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "See Red",
            "Broodbirth Viper",
            "Shadowmage Infiltrator",
            "Ophidian Eye",
            "Hystrodon",
            "Ninja of the Deep Hours",
            "Neurok Commando",
            "Grizzly Bears",
            "Balduvian Bears",
            "Wall of Bone",
            "Twinshot Sniper",
            "Wall of Air",
            "Giant Growth",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "combat-draw-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed =
        match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path) {
            Ok(executed) => executed,
            Err(error) => {
                assert_eq!(
                    expected,
                    CaseCategory::Illegal,
                    "{path:?}: {error:?}\n{source}"
                );
                assert_eq!(path, ExecutionPath::PlayerView, "{error:?}");
                assert_eq!(error.kind(), crate::ComplianceErrorKind::RecipientRejected);
                return String::new();
            }
        };
    assert_eq!(
        executed.report.category, expected,
        "{path:?}: {:?}\n{source}",
        executed.report
    );
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                    | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
            )),
        "{:?}",
        executed.report
    );
    if expected == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &str) {
    for fact in expected
        .lines()
        .filter(|fact| !fact.is_empty() && !fact.contains(" = ["))
    {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

pub(crate) fn canonical_combat_draw_cards_cover_every_printed_clause() {
    for index in [0, 2, 3, 5, 6] {
        let (source, expected) = CASES[index];
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            facts(&run(source, CaseCategory::Legal, path), expected);
        }
    }
}

pub(crate) fn myriad_copies_keep_optional_draw_and_expire_at_end_of_combat() {
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        facts(&run(CASES[1].0, CaseCategory::Legal, path), CASES[1].1);
    }
}

pub(crate) fn morph_and_trample_use_hystrodons_printed_costs_and_damage_trigger() {
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        facts(&run(CASES[4].0, CaseCategory::Legal, path), CASES[4].1);
        let masked = actions(CASES[4].0, "A activate $morph ability printed 3;");
        facts(
            &run(&masked, CaseCategory::Legal, path),
            "$morph.face_down = true;\n$morph.power = 2;\n$morph.toughness = 2;\n$morph.colors = [];\n$morph.subtypes = [];",
        );
        for pool in ["green: 1, colorless: 5", "green: 2, colorless: 3"] {
            let source = CASES[4].0.replace("green: 2, colorless: 4", pool);
            facts(
                &run(
                    &actions(&source, "A activate $morph ability printed 3;"),
                    CaseCategory::Legal,
                    path,
                ),
                "$morph.face_down = true;",
            );
            let underpaid = actions(
                &source,
                "A activate $morph ability printed 3; A activate $morph ability printed 3;",
            );
            run(&underpaid, CaseCategory::Illegal, path);
        }
        let illegal_assignment = CASES[4]
            .0
            .replace("[$blocker: 1, B: 2]", "[$blocker: 0, B: 3]");
        let illegal_assignment = illegal_assignment
            .split("  A choose for")
            .next()
            .unwrap()
            .to_owned()
            + "}\n";
        run(&illegal_assignment, CaseCategory::Illegal, path);
    }
}

pub(crate) fn fear_checks_blocker_color_and_artifact_type() {
    let body = "A attack [$blocked] at B hold; B block [$blocker -> $blocked];";
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        for (blocker, legal) in [
            ("Wall of Bone", true),
            ("Twinshot Sniper", true),
            ("Balduvian Bears", false),
            ("Wall of Air", false),
        ] {
            let source = actions(
                &CASES[2].0.replace(
                    "\"Wall of Bone\" as $blocker",
                    &format!("\"{blocker}\" as $blocker"),
                ),
                body,
            );
            let expected = if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            };
            let output = run(&source, expected, path);
            if legal {
                facts(&output, "A.cards_drawn = 0;\nB.life = 20;");
            }
        }
    }
}

pub(crate) fn shroud_rejects_friendly_and_opposing_spells_and_abilities() {
    let source = CASES[6].0.replace(
        "state {",
        "state { mana A = { green: 1 }; mana B = { green: 1 };",
    );
    let source = source.replacen(
        "state {",
        "definitions { card @pinger { name = \"Generic Shroud Ability Probe\"; types = [creature]; power = 1; toughness = 2; oracle_text = \"{T}: This creature deals 1 damage to any target.\"; } }\nstate {",
        1,
    );
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        for actor in ["A", "B"] {
            let source = source.replace("state {", &format!("state {{\n card @pinger as $pinger {{ owner = {actor}; controller = {actor}; zone = battlefield; controlled_since = before_current_turn; }}"));
            let prefix = if actor == "A" { "" } else { "A pass priority;" };
            for command in [
                format!("{actor} cast \"Giant Growth\" as $probe targeting $commando;"),
                format!("{actor} activate $pinger ability printed 1 targeting $commando;"),
            ] {
                let body = format!("{prefix} {command}");
                // Prove setup and the same action succeed against an ordinary creature.
                run(
                    &actions(&source, &body.replace("$commando", "$pinger")),
                    CaseCategory::Legal,
                    path,
                );
                run(&actions(&source, &body), CaseCategory::Illegal, path);
            }
        }
    }
}

pub(crate) fn optional_combat_draw_can_be_declined_for_each_creature() {
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        for (index, alias) in [
            (2, "shadowmage"),
            (4, "hystrodon"),
            (5, "ninja"),
            (6, "commando"),
        ] {
            let source = CASES[index].0.replace(
                &format!("A choose for ${alias} choice 0 = 1;"),
                "A cancel decision;",
            );
            facts(
                &run(&source, CaseCategory::Legal, path),
                "A.cards_drawn = 0;\n$drawn.zone = A.library;",
            );
        }
        let viper = CASES[1]
            .0
            .replace("  player C { life = 20; }", "")
            .replace("  player D { life = 20; }", "")
            .replace("upcoming = [B, C, D, A]", "upcoming = [B, A]");
        let viper = actions(
            &viper,
            "A attack [$viper] at B hold; B block []; A pass priority; B pass priority; A pass priority; B pass priority; A choose for $viper choice 0 = 1;",
        );
        facts(
            &run(&viper, CaseCategory::Legal, path),
            "A.cards_drawn = 1;\nB.life = 17;\n$drawn.zone = A.hand;",
        );
    }
}

#[test]
fn ophidian_eye_counts_noncombat_damage_only_to_its_controllers_opponents() {
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/attached-opponent-optional-draw.mtg"
    );
    assert!(source.contains("mana A = { blue: 4 }"));
    assert!(source.contains("A cast \"Curiosity\" as $curiosity"));
    let source = source
        .replace("mana A = { blue: 4 }", "mana A = { blue: 4, colorless: 2 }")
        .replace("A cast \"Curiosity\" as", "A cast \"Ophidian Eye\" as");
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        facts(
            &run(&source, CaseCategory::Legal, path),
            "A.cards_drawn = 1;\n$draw.zone = A.hand;\n$reserve.zone = A.library;\nA.life = 19;\nB.life = 18;",
        );
    }
}

pub(crate) fn see_red_tracks_any_attack_and_only_its_controllers_end_step() {
    let source = CASES[0].0;
    let cast = "A cast $aura targeting $bear;";
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let combat = actions(
            source,
            &format!("{cast} A attack [$bear] at B hold; B block [$blocker -> $bear];"),
        );
        facts(
            &run(&combat, CaseCategory::Legal, path),
            "$aura.zone = battlefield;\n$bear.power = 4;\n$bear.toughness = 3;\n$bear.damage = 0;\n$blocker.zone = B.graveyard;",
        );
        let another = source.replace("state {", "state { card \"Balduvian Bears\" as $other { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
        let another = actions(
            &another,
            &format!("{cast} A attack [$other] at B; B attack [] at A;"),
        );
        facts(
            &run(&another, CaseCategory::Legal, path),
            "$aura.zone = battlefield;\n$bear.power = 4;\n$bear.toughness = 3;\nB.life = 18;",
        );
        let no_attack = actions(
            source,
            &format!(
                "{cast} A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;"
            ),
        );
        facts(
            &run(&no_attack, CaseCategory::Legal, path),
            "$aura.zone = A.graveyard;\n$bear.power = 2;\n$bear.toughness = 2;",
        );
    }
}
