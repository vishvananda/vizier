//! Recipient impact: a typed pregame permission, opening-hand completion status,
//! and private hand-choice continuation. `static_opening_battlefield` owns the
//! content program; `game::opening_battlefield` uses the existing shared engine
//! zone-change procedure via `opening_hands`. Both recipients wire-round-trip
//! views and reconstruct independent roots throughout each positive fixture.
//! `foundation.opening_battlefield.selection` includes plain-hand and library
//! near misses; `decline` and `creature_ready` prove optionality and first-turn
//! control. `late_hand` provides native refusal after setup. Leyline Axe covers
//! the canonical composition with equipment, double strike and trample.
//! Local proof is bound to this packet; unified integration admission remains
//! unverified until the integration owner validates the unified base.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, parse_input,
};

pub(crate) fn generic_opening_placement_and_decline_execute_through_fixture_adapter() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Leyline Axe",
        "Leyline of Sanctity",
        "Urza's Bauble",
        "Animate Artifact",
        "Black Lotus",
        "Island",
    ])
    .unwrap();
    for source in [
        include_str!("../../../compliance/cases/foundation/opening-battlefield/selection.mtg"),
        include_str!("../../../compliance/cases/foundation/opening-battlefield/decline.mtg"),
        include_str!("../../../compliance/cases/foundation/opening-battlefield/creature-ready.mtg"),
    ] {
        let parsed = parse_input(source, "opening.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap();
            assert_eq!(
                result.report.category,
                CaseCategory::Legal,
                "{:?}",
                result.report
            );
        }
    }
}

pub(crate) fn leyline_axe_pregame_equipment_combat_executes_through_fixture_adapter() {
    const AXE: &str = r#"{"oracle_id":"4f597675-0f6d-438c-990c-337171927a5e","name":"Leyline Axe","layout":"normal","mana_cost":"{4}","type_line":"Artifact — Equipment","oracle_text":"If this card is in your opening hand, you may begin the game with it on the battlefield.\nEquipped creature gets +1/+1 and has double strike and trample.\nEquip {3} ({3}: Attach to target creature you control. Equip only as a sorcery.)","keywords":["Equip"]}"#;
    let compiler = CasePackCompiler::for_oracle_sources(AXE).unwrap();
    let parsed = parse_input(
        include_str!("../../../compliance/cases/sets/FDN/leyline-axe.mtg"),
        "axe.mtg",
    )
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        assert_eq!(
            result.report.category,
            CaseCategory::Legal,
            "{:?}",
            result.report
        );
    }
}
