//! While a chosen card waits behind its entry question, only the player who
//! answers receives it.
use vizier_magic::SimulationError;
use vizier_protocol::vizier::test::compliance::v1 as proto;

const SEARCH: &str =
    include_str!("../../../compliance/cases/foundation/entry-question/search-two-answers.mtg");
const HAND: &str =
    include_str!("../../../compliance/cases/foundation/entry-question/effect-from-hand.mtg");

/// These cards are not in the published pack.
fn compiler() -> crate::CasePackCompiler {
    let sources = include_str!("../../../fixtures/cards/entry-question-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Skyshroud Claim",
            "Growth Spiral",
            "Stomping Ground",
            "Temple Garden",
            "Forest",
            "Island",
        ],
        &sources,
    )
    .unwrap()
}

#[test]
fn only_the_chooser_receives_the_cards_behind_a_waiting_entry_question() {
    let compiler = compiler();
    for (name, source, entrants) in [("search", SEARCH, 2), ("hand", HAND, 1)] {
        let parsed = crate::parse_input(source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let fixture = crate::build_fixture(&input, pack).unwrap();
        // Stop at the last checkpoint, where an entry question waits.
        let count = input
            .actions
            .iter()
            .rposition(|action| matches!(action.kind, Some(proto::action::Kind::Runner(_))))
            .unwrap();
        let fixture =
            crate::execute::prefix_test_support::native_prefix(fixture, &input, count).unwrap();

        let chooser = fixture.players["A"];
        let own = fixture.engine.semantic_reference_graph(chooser).unwrap();
        assert_eq!(
            own.entry_selection.as_ref().map(Vec::len),
            Some(entrants),
            "{name}"
        );
        if let Err(error) = crate::player_view_sequence_tests::rebuild(&fixture.engine, &own) {
            panic!("{name}: independent root of the chooser: {error:?}");
        }

        let other = fixture.players["B"];
        let hidden = fixture.engine.semantic_reference_graph(other).unwrap();
        assert!(hidden.entry_selection.is_none(), "{name}");
        assert!(hidden.pending_entry_values.is_none(), "{name}");
        assert!(hidden.visible_library.is_empty(), "{name}");
        assert!(hidden.visible_other_hands.is_empty(), "{name}");
        assert!(hidden.is_private_wait_for(other), "{name}");
        assert!(
            crate::player_view_sequence_tests::rebuild(&fixture.engine, &hidden)
                .is_err_and(|error| error == SimulationError::IncompleteKnowledge),
            "{name}"
        );
    }
}
