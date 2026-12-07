//! Recipient impact: compose the existing `compiler_morph`, activated damage,
//! self-pump and Phyrexian payment owners; no new shared representation.
//! Canonical set cases and the rejection tests below exercise both recipients
//! and view wire round trips at casting, turn-up, payment, damage and cleanup.
//! This checkout is covered; unified integration admission remains unverified.
//! Positive cases: set.TSP.fledgling-mawcor and set.NPH.moltensteel-dragon.
//! Rejection foundations: `foundation.combat.flying_rejects_ground_blocker`,
//! `foundation.effects.activated_tap_source_tapped`,
//! `foundation.effects.activated_tap_summoning_sick` and
//! `foundation.mana.phyrexian_activation_unaffordable`.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const MAWCOR: &str = include_str!("../../../compliance/cases/sets/TSP/fledgling-mawcor.mtg");
const MAWCOR_LAND: &str = "card \"Teferi's Isle\" as $morph_land {";
const DRAGON: &str = include_str!("../../../compliance/cases/sets/NPH/moltensteel-dragon.mtg");
const PATHS: [ExecutionPath; 2] = [ExecutionPath::Native, ExecutionPath::PlayerView];

fn run(
    source: &str,
    count: usize,
    category: CaseCategory,
    path: ExecutionPath,
) -> (Option<ExecutedFixture>, String) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Fledgling Mawcor",
            "Moltensteel Dragon",
            "Updraft Elemental",
            "Fortress Crab",
            "Eager Cadet",
            "Jace Beleren",
            "Storm Crow",
            "Teferi's Isle",
            "Urza's Bauble",
            "Mountain",
            "Island",
            "Forest",
            "Plains",
            "Swamp",
        ])
        .expect("canonical Oracle sources")
    });
    let mut parsed = parse_input(source, "morph-phyrexian-packet.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed =
        match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path) {
            Ok(executed) => executed,
            Err(error) => {
                assert_eq!(category, CaseCategory::Illegal, "{error:?}");
                assert_eq!(path, ExecutionPath::PlayerView, "{error:?}");
                assert_eq!(
                    error.kind(),
                    crate::ComplianceErrorKind::RecipientRejected,
                    "{error:?}"
                );
                return (None, String::new());
            }
        };
    assert_eq!(
        executed.report.category, category,
        "{path:?}: {:?}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        executed.report
    );
    if category == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    } else {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    let output = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
    (Some(executed), output)
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn keywords(executed: &ExecutedFixture, alias: &str) -> Vec<String> {
    let engine = &executed.fixture.engine;
    let object = crate::observe::live_aliases(engine, &executed.lineages)[alias];
    let registry = &engine.card_pack().catalog().registries.keywords;
    let mut names = engine
        .current_characteristics(object)
        .unwrap()
        .keywords
        .iter()
        .map(|id| registry.get(*id).unwrap().external_id.clone())
        .collect::<Vec<_>>();
    names.sort();
    names
}

pub(crate) fn mawcor_combat_agrees_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[("sets/TSP/fledgling-mawcor", 0)]);
}

pub(crate) fn dragon_combat_and_cleanup_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[("sets/NPH/moltensteel-dragon", 0)]);
}

pub(crate) fn mawcor_masks_abilities_and_restores_flying_when_turned_up() {
    let source = actions(MAWCOR, "A activate $masked ability printed 3; A activate $hidden ability printed 3; A activate $masked ability printed 3;")
        .replace("colorless: 6", "blue: 2, colorless: 6");
    for path in PATHS {
        let (masked, output) = run(&source, 2, CaseCategory::Legal, path);
        facts(
            &output,
            &[
                "$masked.face_down = true;",
                "$masked.power = 2;",
                "$masked.toughness = 2;",
                "$masked.colors = [];",
            ],
        );
        assert!(keywords(masked.as_ref().unwrap(), "masked").is_empty());
        let (revealed, _) = run(&source, 3, CaseCategory::Legal, path);
        assert_eq!(
            keywords(revealed.as_ref().unwrap(), "masked"),
            ["Flying", "Morph"]
        );
        assert!(keywords(revealed.as_ref().unwrap(), "hidden").is_empty());
    }
}

pub(crate) fn mawcor_requires_exact_cast_and_turn_up_payments() {
    for path in PATHS {
        run(
            &MAWCOR.replace("colorless: 6", "colorless: 2").replace(
                MAWCOR_LAND,
                "card \"Teferi's Isle\" as $morph_land { tapped = true;",
            ),
            1,
            CaseCategory::Illegal,
            path,
        );
    }
    refuse_morph_mana("blue: 1, colorless: 3");
    refuse_morph_mana("red: 2, colorless: 3");
}

fn refuse_morph_mana(mana: &str) {
    let short = actions(
        MAWCOR,
        "A activate $masked ability printed 3; A activate $masked ability printed 3;",
    )
    .replace("colorless: 6", mana)
    .replace(
        MAWCOR_LAND,
        "card \"Teferi's Isle\" as $morph_land { tapped = true;",
    );
    for path in PATHS {
        run(&short, 1, CaseCategory::Legal, path);
        run(&short, 2, CaseCategory::Illegal, path);
    }
}

pub(crate) fn mawcor_tap_cost_and_any_target_domain_are_exact() {
    for path in PATHS {
        let own_player = actions(
            MAWCOR,
            "A activate $player_shooter ability printed 2 targeting A;",
        );
        let (_, output) = run(&own_player, usize::MAX, CaseCategory::Legal, path);
        facts(&output, &["A.life = 19;", "$player_shooter.tapped = true;"]);
        let repeated = actions(
            MAWCOR,
            "A activate $player_shooter ability printed 2 targeting B; A activate $player_shooter ability printed 2 targeting B;",
        );
        run(&repeated, 1, CaseCategory::Legal, path);
        run(&repeated, 2, CaseCategory::Illegal, path);
        let sick = actions(MAWCOR, "A cast $player_shooter; A activate $player_shooter ability printed 2 targeting A;")
            .replace("card \"Fledgling Mawcor\" as $player_shooter { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }", "card \"Fledgling Mawcor\" as $player_shooter { owner = A; zone = hand; }")
            .replace("colorless: 6", "blue: 1, colorless: 3");
        run(&sick, 1, CaseCategory::Legal, path);
        run(&sick, 2, CaseCategory::Illegal, path);
        let noncreature = actions(
            MAWCOR,
            "A activate $player_shooter ability printed 2 targeting $morph_land;",
        );
        run(&noncreature, usize::MAX, CaseCategory::Illegal, path);
    }
}

pub(crate) fn both_flyers_refuse_ground_blockers() {
    let ground = DRAGON.replace(
        "card \"Updraft Elemental\" as $attacker",
        "card \"Fortress Crab\" as $attacker",
    );
    for (source, attacker, blocker) in [
        (MAWCOR, "player_shooter", "victim"),
        (ground.as_str(), "dragon", "attacker"),
    ] {
        let body =
            format!("A attack [${attacker}] at B hold; B block [${blocker} -> ${attacker}];");
        let source = actions(source, &body);
        for path in PATHS {
            run(&source, 1, CaseCategory::Legal, path);
            run(&source, 2, CaseCategory::Illegal, path);
        }
    }
}

pub(crate) fn dragon_payment_amounts_and_stacked_self_pumps_are_observable() {
    for path in PATHS {
        for (count, life) in [
            (2, "A.life = 20;"),
            (3, "A.life = 18;"),
            (4, "A.life = 14;"),
        ] {
            let (_, output) = run(DRAGON, count, CaseCategory::Legal, path);
            facts(
                &output,
                &[life, "$dragon.power = 5;", "$dragon.toughness = 4;"],
            );
        }
        let (_, output) = run(DRAGON, 5, CaseCategory::Legal, path);
        facts(
            &output,
            &[
                "A.life = 12;",
                "$dragon.power = 6;",
                "$dragon.toughness = 4;",
                "$mana_cast.power = 4;",
                "$mixed_cast.power = 4;",
                "$life_cast.power = 4;",
            ],
        );
    }
}

pub(crate) fn dragon_life_payments_do_not_replace_generic_mana_or_unaffordable_life() {
    for path in PATHS {
        let cast = actions(DRAGON, "A cast $mana_cast;");
        let mixed_generic = cast.replace("red: 4, colorless: 12", "red: 2, colorless: 3");
        let (_, output) = run(&mixed_generic, 1, CaseCategory::Legal, path);
        facts(&output, &["A.life = 18;", "$mana_cast.zone = battlefield;"]);
        let short = cast.replace("red: 4, colorless: 12", "red: 2, colorless: 1");
        run(&short, 1, CaseCategory::Illegal, path);
        let short = cast.replace("red: 4, colorless: 12", "colorless: 3");
        run(&short, 1, CaseCategory::Illegal, path);
        let activation = actions(DRAGON, "A activate $dragon ability printed 2;")
            .replace("life = 20", "life = 1")
            .replace("red: 4, colorless: 12", "colorless: 12");
        run(&activation, 1, CaseCategory::Illegal, path);
    }
}
