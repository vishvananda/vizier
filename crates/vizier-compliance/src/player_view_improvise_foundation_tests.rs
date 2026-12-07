//! Improvise is checked through issued recipient actions and cost roots.
use crate::player_view_retained_cost_tests::compare_cases;

#[cfg(test)]
#[path = "player_view_improvise_root_tests.rs"]
pub(crate) mod roots;

pub(crate) fn improvise_foundations_and_exemplars_agree_through_player_view() {
    compare_cases(&[
        ("foundation/04-mana/improvise-artifacts-pay-generic", 0),
        ("foundation/04-mana/improvise-sick-artifact-creature", 0),
        ("foundation/04-mana/improvise-combines-colored-mana", 0),
        ("foundation/04-mana/improvise-instant", 0),
        ("foundation/04-mana/improvise-chosen-x", 0),
        ("foundation/04-mana/improvise-after-mana-abilities", 0),
        ("foundation/04-mana/improvise-phased-out", 1),
        ("foundation/04-mana/improvise-near-miss", 1),
        ("foundation/04-mana/improvise-nonartifact", 1),
        ("foundation/04-mana/improvise-tapped", 1),
        ("foundation/04-mana/improvise-opponents-artifact", 1),
        ("foundation/04-mana/improvise-colored-symbol", 1),
        ("foundation/04-mana/improvise-no-double-use", 1),
        ("foundation/04-mana/improvise-overpayment", 1),
        ("sets/AER/foundry-assembler", 0),
        ("sets/AER/sweatworks-brawler", 1),
        ("sets/AER/wind-kin-raiders", 1),
        ("sets/AER/bastion-inventor", 1),
    ]);
}

#[test]
fn hypothetical_improvise_refuses_colorless_and_snow_symbols() {
    let cases = [
        (
            "improvise-colorless-symbol",
            include_bytes!("testdata/improvise-colorless-symbol.mtg").as_slice(),
            include_str!("testdata/improvise-colorless-symbol.check"),
        ),
        (
            "improvise-snow-symbol",
            include_bytes!("testdata/improvise-snow-symbol.mtg").as_slice(),
            include_str!("testdata/improvise-snow-symbol.check"),
        ),
    ];
    let mut run = crate::adapter::fixture_session_for_sources(&cases.map(|(_, source, _)| source))
        .expect("focused Improvise compiler");
    for (name, source, check) in cases {
        assert_eq!(check.trim(), "illegal;");
        for (path, reason) in [
            (crate::ExecutionPath::Native, "cannot_pay"),
            (
                crate::ExecutionPath::PlayerView,
                "PlayerView action binding: InvalidAction; intent=Some(CastSpell",
            ),
        ] {
            let result = run(source, name, path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 1, "{name} {path:?}: {output}");
            assert!(output.starts_with(reason), "{name} {path:?}: {output}");
        }
    }
}

#[test]
fn exemplar_rejections_happen_after_successful_improvise_casts() {
    use crate::{
        CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture_with_path,
        parse_input,
    };
    use vizier_magic::state::ZoneKind;
    let names = ["Sweatworks Brawler", "Wind-Kin Raiders", "Bastion Inventor"];
    let compiler = CasePackCompiler::for_named_cards(&[
        "Sweatworks Brawler",
        "Wind-Kin Raiders",
        "Bastion Inventor",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    for (name, source) in names.into_iter().zip([
        include_str!("../../../compliance/cases/sets/AER/sweatworks-brawler.mtg"),
        include_str!("../../../compliance/cases/sets/AER/wind-kin-raiders.mtg"),
        include_str!("../../../compliance/cases/sets/AER/bastion-inventor.mtg"),
    ]) {
        let parsed = parse_input(source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let built = build_fixture(&input, pack).unwrap();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let mut selected = input.clone();
            let expected = if path == crate::ExecutionPath::PlayerView {
                // The final illegal action can be refused at recipient binding.
                // Independently prove every preceding action completed; the paired
                // adapter run above checks the final refusal through issued actions.
                selected.actions.pop();
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            };
            let result = execute_fixture_with_path(built.clone(), &selected, path).unwrap();
            assert_eq!(
                result.report.category, expected,
                "{name}: {:?}",
                result.report
            );
            assert_eq!(
                result.report.outcomes.len(),
                selected.actions.len(),
                "all preceding actions must complete"
            );
            let engine = result.fixture.engine;
            let definition = engine.card_pack().id_for_name(name).unwrap();
            let board = engine.state().active_flow_context().unwrap();
            let battlefield = board
                .objects_in(board.location(ZoneKind::Battlefield, None).unwrap())
                .unwrap();
            assert!(
                battlefield.iter().any(|id| engine
                    .state()
                    .active_object(*id)
                    .unwrap()
                    .representation
                    .card_like()
                    .is_some_and(|card| card.card_definition() == Some(definition))),
                "{name} resolved before rejection"
            );
        }
    }
}
