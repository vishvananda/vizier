//! These cards compose existing combat, counter, morph and source-pump owners.
//! The prowess renderer changes keyword grouping, without a new wire variant.
//! Owners: `vizier_content_magic::rules_text`, `vizier_magic::game` combat and counters,
//! and the existing face-down action/payment and `PlayerView` owners.
//! Positive cases are the eight set fixtures below plus
//! `foundation.effects.other_subtype_creatures` and
//! `foundation.casting.duplicate_prowess_cleanup`; negative payment fixtures
//! derive from the same sources with insufficient mana or a wrong colored pip.
//! Both recipients are checked at each action, choice, payment and zone change,
//! with serialized views and independent roots through the `PlayerView` driver.
//! Base: `a9543c364d1a1a6bf4eb6f79d4d83c115d757a54`. These paired tests cover
//! this checkout; unified integration admission is unverified.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

macro_rules! fixture {
    ($stem:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/", $stem, ".mtg")),
            include_str!(concat!("../../../compliance/cases/", $stem, ".check")),
        )
    };
}

const MORPHS: [(&str, &str); 5] = [
    fixture!("sets/DTK/ojutai-interceptor"),
    fixture!("sets/DTK/misthoof-kirin"),
    fixture!("sets/LGN/sootfeather-flock"),
    fixture!("sets/KTK/sage-eye-harrier"),
    fixture!("sets/FUT/whip-spine-drake"),
];

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Zuberi, Golden Feather",
            "Aven Brigadier",
            "Storm Crow",
            "Ancient Carp",
            "Jenara, Asura of War",
            "Thor Odinson",
            "Blessed Wine",
            "Ornithopter",
            "Urza's Bauble",
            "Aven Envoy",
            "Ojutai Interceptor",
            "Misthoof Kirin",
            "Sootfeather Flock",
            "Sage-Eye Harrier",
            "Whip-Spine Drake",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, path: ExecutionPath) -> String {
    run_category(source, path, CaseCategory::Legal)
}

fn run_category(source: &str, path: ExecutionPath, category: CaseCategory) -> String {
    let parsed = parse_input(source, "flying-keyword-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
        .unwrap_or_else(|error| panic!("{path:?}: {error:?}\n{source}"));
    assert_eq!(
        result.report.category, category,
        "{path:?}: {:?}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    if category == CaseCategory::Legal {
        assert!(result.report.replay_checked);
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn paired(source: &str, expected: &str) {
    let native = run(source, ExecutionPath::Native);
    let recipient = run(source, ExecutionPath::PlayerView);
    assert_eq!(native, recipient);
    for fact in expected
        .lines()
        .filter(|fact| !fact.is_empty() && *fact != "legal;")
    {
        assert!(
            native.lines().any(|line| line == fact),
            "missing {fact}:\n{native}"
        );
    }
}

pub(crate) fn other_griffins_and_repeated_self_counters_agree_through_player_view() {
    for (source, expected) in [
        fixture!("sets/MIR/zuberi-golden-feather"),
        fixture!("sets/ARB/jenara-asura-of-war"),
        fixture!("foundation/05-effects/other-subtype-creatures"),
    ] {
        paired(source, expected);
    }
}

pub(crate) fn five_morph_and_megamorph_cards_agree_through_player_view() {
    for (source, expected) in MORPHS {
        paired(source, expected);
    }
}

pub(crate) fn duplicate_prowess_combat_and_cleanup_agree_through_player_view() {
    for (source, expected) in [
        fixture!("sets/MSH/thor-odinson"),
        fixture!("foundation/02-casting/duplicate-prowess-cleanup"),
    ] {
        paired(source, expected);
    }
}

fn exact_turn_up_payment(source: &str, mana: &str, generic: u8) {
    let original = source
        .lines()
        .find(|line| line.trim_start().starts_with("mana A ="))
        .unwrap();
    let header = source.split_once("actions {").unwrap().0;
    let exact = format!("{header}actions {{ A activate $morph ability printed 2; A activate $morph ability printed 2; }}")
        .replace(original, &format!("  mana A = {mana};"));
    // Every exact pool here has a single colored pip: spending one less generic
    // mana must reject turn-up after the face-down cast has already succeeded.
    let short = exact.replace(
        &format!("colorless: {generic}"),
        &format!("colorless: {}", generic - 1),
    );
    let wrong_color = exact
        .replace("blue: 1", "red: 1")
        .replace("white: 1", "red: 1")
        .replace("black: 1", "red: 1");
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let output = run(&exact, path);
        assert!(
            output
                .lines()
                .any(|line| line == "$morph.face_down = false;")
        );
    }
    for negative in [&short, &wrong_color] {
        let output = run_category(negative, ExecutionPath::Native, CaseCategory::Illegal);
        assert!(output.contains("action[0].result = committed;"), "{output}");
        assert!(output.contains("action[1].result = rejected;"), "{output}");
        let parsed = parse_input(negative, "turn-up-refusal.mtg").unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let error = execute_fixture_with_path(
            build_fixture(&input, pack).unwrap(),
            &input,
            ExecutionPath::PlayerView,
        )
        .err()
        .expect("unaffordable turn-up must be refused");
        assert_eq!(error.kind(), crate::ComplianceErrorKind::RecipientRejected);
        let diagnostic = error.to_string();
        assert!(
            diagnostic.contains("PlayerView action binding: InvalidAction"),
            "{error:?}"
        );
        assert!(diagnostic.contains("ability_ordinal: 1"), "{error:?}");
    }
}

pub(crate) fn megamorph_requires_exact_mana_and_colored_pips() {
    exact_turn_up_payment(MORPHS[0].0, "{ blue: 1, colorless: 6 }", 6);
    exact_turn_up_payment(MORPHS[1].0, "{ white: 1, colorless: 4 }", 4);
}

pub(crate) fn morph_requires_exact_mana_and_uses_the_printed_turn_up_color() {
    exact_turn_up_payment(MORPHS[2].0, "{ black: 1, colorless: 6 }", 6);
    exact_turn_up_payment(MORPHS[3].0, "{ white: 1, colorless: 6 }", 6);
    exact_turn_up_payment(MORPHS[4].0, "{ white: 1, colorless: 5 }", 5);
}
