//! Recipient impact: these cards compose existing level-band, combat restriction,
//! lifelink, source-combat pump, destroy-target union, morph and madness shapes.
//! Compiler owners are `compiler_leveler`, `compiler_static`, `compiler_triggers`,
//! `compiler_temporary_pump` and keyword parsing; Magic's combat, casting,
//! continuous-effect and payment owners supply runtime behavior. No shape changes.
//! Positive proof includes `set.ROE.escaped-null`, `set.SOI.biting-rain`,
//! `set.KTK.abzan-guide` and `set.KTK.sidisi-s-pet`; negative proof includes
//! `foundation.combat.blocker_power_prohibition_rejects_threshold` and
//! `foundation.leveler.reject_end_step`. The linked foundation cases exercise
//! boundaries. These tests inspect discard/exile, face-down and resolution
//! boundaries as well as final results. Native evidence only: recipient admission
//! remains unverified pending an exact report from the unified integration checkout.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const PRINCESS: &str = include_str!("testdata/sets-ELD-beloved-princess-mutation.mtg");
const OUTRIDER: &str = source!("ROE/ikiral-outrider");
const ACOLYTE: &str = include_str!("testdata/shattered-acolyte-probe.mtg");
const PET: &str = source!("KTK/sidisi-s-pet");
const GUIDE: &str = source!("KTK/abzan-guide");
const RAIN: &str = include_str!("testdata/biting-rain-probe.mtg");
const BIDDING: &str = include_str!("testdata/gisa-s-bidding-probe.mtg");

#[test]
fn unprinted_siphon_witness_filters_damage_by_lifelink() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "syphon-sliver-damage-filter",
        include_bytes!("testdata/syphon-sliver-original.mtg"),
        include_str!("testdata/syphon-sliver-original.check"),
    )]);
}

fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Beloved Princess",
            "Ikiral Outrider",
            "Escaped Null",
            "Shattered Acolyte",
            "Eager Cadet",
            "Sidisi's Pet",
            "Abzan Guide",
            "Biting Rain",
            "Gisa's Bidding",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "lifelink-card-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error}\n{source}"));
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
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let successful = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..successful]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(!matches!(
            result.report.diagnostic.as_deref(),
            Some("no_priority" | "priority_unavailable")
        ));
    }
    result.fixture.objects = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    result
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(result: &ExecutedFixture, source: &str, expected: &[&str]) {
    let parsed = parse_input(source, "packet.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    let output = serialize_observation(&observe(result, &input).unwrap()).unwrap();
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn princess_rejects_threshold_and_larger_current_power() {
    run(PRINCESS, true);
    for power in [3, 4, 9] {
        let blocker = "card \"Amphin Cutthroat\" as $blocker {";
        assert!(PRINCESS.contains(blocker));
        let source = PRINCESS.replace(
            blocker,
            &format!("{blocker} counters = {{\"+1/+1\": {}}};", power - 2),
        );
        run(&source, false);
    }
}

pub(crate) fn level_up_requires_four_mana_and_sorcery_timing() {
    let source = actions(OUTRIDER, "A activate $outrider ability printed 1;");
    run(&source, true);
    run(&source.replace("colorless: 20", "colorless: 3"), false);
    run(
        &source.replace(
            "phase = precombat_main; step = none",
            "phase = ending; step = end",
        ),
        false,
    );
    run(&source.replace("active = A;", "active = B;"), false);
}

pub(crate) fn sacrifice_destroy_rejects_creatures_and_cannot_repeat_payment() {
    let source = actions(
        ACOLYTE,
        "A activate $acolyte ability printed 2 targeting $artifact;",
    );
    run(&source, true);
    run(&source.replace("colorless: 2", "colorless: 0"), false);
    run(
        &source.replace(
            "card \"Urza's Bauble\" as $artifact",
            "card \"Eager Cadet\" as $artifact",
        ),
        false,
    );
    let repeat = actions(
        ACOLYTE,
        "A activate $acolyte ability printed 2 targeting $artifact;\nA activate $acolyte ability printed 2 targeting $enchantment;",
    );
    run(&repeat, false);
}

pub(crate) fn morph_checks_colored_payment_and_turns_up_at_instant_speed() {
    for (source, alias) in [(PET, "pet"), (GUIDE, "guide")] {
        let cast = actions(source, &format!("A activate ${alias} ability printed 2;"));
        let result = run(&cast, true);
        facts(
            &result,
            &cast,
            &[
                &format!("${alias}.face_down = true;"),
                &format!("${alias}.power = 2;"),
                &format!("${alias}.toughness = 2;"),
            ],
        );
        let body = format!(
            "A activate ${alias} ability printed 2;\nA attack [${alias}] at B hold;\nA activate ${alias} ability printed 2;"
        );
        // The face-up cost is paid in a later step, so it comes from lands.
        let names: &[&str] = if alias == "pet" {
            &["Swamp", "Island"]
        } else {
            &["Plains", "Swamp", "Forest", "Island", "Island"]
        };
        let script = actions(source, &body);
        let with_lands = |missing: &str| {
            let mut lines = String::new();
            for (index, name) in names.iter().enumerate() {
                let name = if *name == missing { "Island" } else { name };
                lines += &crate::script_permanents::named("A", name, "a_land", [index]);
            }
            script.replacen("state {", &format!("state {{{lines}"), 1)
        };
        let face_up = with_lands("");
        let result = run(&face_up, true);
        facts(
            &result,
            &face_up,
            &[&format!("${alias}.face_down = false;")],
        );
        run(&with_lands("Swamp"), false);
        if alias == "guide" {
            run(&with_lands("Plains"), false);
            run(&with_lands("Forest"), false);
        }
    }
}

pub(crate) fn madness_exiles_before_optional_cast_and_rain_locks_its_creatures() {
    for (source, alias) in [(RAIN, "rain"), (BIDDING, "bidding")] {
        let discard = actions(
            source,
            &format!("A cast $source targeting A;\nA choose for $source choice 0 = ${alias};"),
        );
        let result = run(&discard, true);
        facts(&result, &discard, &[&format!("${alias}.zone = exile;")]);
        let decline = actions(
            source,
            &format!(
                "A cast $source targeting A;\nA choose for $source choice 0 = ${alias};\nA pass priority; B pass priority;\nA choose for ${alias} choice 0 = [];"
            ),
        );
        let result = run(&decline, true);
        facts(
            &result,
            &decline,
            &[&format!("${alias}.zone = A.graveyard;")],
        );
    }
    let (before_cleanup, _) = RAIN.split_once("  A attack [$ally]").unwrap();
    let before_cleanup = format!("{before_cleanup}}}\n");
    let result = run(&before_cleanup, true);
    facts(
        &result,
        &before_cleanup,
        &[
            "$ally.power = 1;",
            "$ally.toughness = 1;",
            "$enemy.power = 1;",
            "$enemy.toughness = 1;",
            "$late.power = 3;",
            "$late.toughness = 3;",
        ],
    );
}

pub(crate) fn bidding_creates_exactly_two_tokens_for_the_caster() {
    let result = run(BIDDING, true);
    assert_eq!(
        result
            .fixture
            .objects
            .keys()
            .filter(|alias| alias.starts_with("created_token_"))
            .count(),
        2
    );
    for alias in ["created_token_1", "created_token_2"] {
        let object = result.fixture.objects[alias];
        assert_eq!(
            result
                .fixture
                .engine
                .current_characteristics(object)
                .unwrap()
                .controller,
            Some(result.fixture.players["A"])
        );
    }
    facts(
        &result,
        BIDDING,
        &[
            "$created_token_1.power = 2;",
            "$created_token_1.toughness = 2;",
            "$created_token_2.power = 2;",
            "$created_token_2.toughness = 2;",
        ],
    );
}
