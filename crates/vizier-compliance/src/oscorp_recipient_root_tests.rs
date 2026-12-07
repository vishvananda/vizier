//! Oscorp's discard permission and graveyard-entry trigger survive recipient roots.
use super::new_print_recipient_support_tests::{object_in_zone, root};
use vizier_magic::{MagicCommand, state::ZoneKind};

const ORACLE: &str = "f432eb6a-f1bf-4ce7-b915-1488dccb4bb9";
const SOURCE: &str =
    include_str!("../../../compliance/cases/foundation/02-casting/mayhem-land.mtg");

#[test]
fn discarded_oscorp_play_and_graveyard_entry_trigger_survive_both_roots() {
    let source = serde_json::from_str(include_str!(
        "testdata/printed-recipient-roots/oscorp.jsonl"
    ))
    .unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &["Oscorp Industries", "Tireless Tribe"],
        &[source],
    )
    .unwrap();
    let parsed = crate::parse_input(SOURCE, "printed Oscorp").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let fixture = crate::execute::prefix_test_support::native_prefix(fixture, &input, 1).unwrap();
    let a = fixture.players["A"];
    let b = fixture.players["B"];
    let original = fixture.engine;
    object_in_zone(&original, ORACLE, ZoneKind::Graveyard, Some(a));
    for viewer in [a, b] {
        let mut baseline = original.clone();
        let mut rebuilt = root(&original, viewer).expect("discarded Oscorp root");
        for engine in [&mut baseline, &mut rebuilt] {
            let land = object_in_zone(engine, ORACLE, ZoneKind::Graveyard, Some(a));
            crate::player_view_sequence_tests::submit(
                engine,
                a,
                MagicCommand::PlayLand { object: land },
            );
            object_in_zone(engine, ORACLE, ZoneKind::Battlefield, None);
            let graph = engine.semantic_reference_graph(a).unwrap();
            assert_eq!(
                graph.players.iter().find(|p| p.id == a).unwrap().life.get(),
                20
            );
            assert!(
                !graph.stack.is_empty(),
                "graveyard-entry life-loss trigger is pending"
            );
            crate::player_view_sequence_tests::pass(engine);
            crate::player_view_sequence_tests::pass(engine);
            let graph = engine.semantic_reference_graph(a).unwrap();
            assert_eq!(
                graph.players.iter().find(|p| p.id == a).unwrap().life.get(),
                18
            );
        }
        for recipient in [a, b] {
            assert_eq!(
                baseline.semantic_reference_graph(recipient).unwrap(),
                rebuilt.semantic_reference_graph(recipient).unwrap()
            );
        }
    }
}

#[test]
fn original_mayhem_and_fish_scopes_remain_pairwise_covered() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "mayhem-land-exact-original",
            include_bytes!("testdata/mayhem-land-exact-original.mtg").as_slice(),
            include_str!("testdata/mayhem-land-exact-original.check"),
        ),
        (
            "gift-fish-exact-original",
            include_bytes!("testdata/gift-fish-exact-original.mtg").as_slice(),
            include_str!("testdata/gift-fish-exact-original.check"),
        ),
    ]);
}
