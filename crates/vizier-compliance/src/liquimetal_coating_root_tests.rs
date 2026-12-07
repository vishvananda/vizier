//! Printed temporary type grants survive independent recipient roots and cleanup.
use super::new_print_recipient_support_tests::{object_in_zone, root};
use vizier_core::PlayerId;
use vizier_magic::{MagicEngine, state::ZoneKind};

const WORMS: &str = "9638ec0c-c8bf-4aa5-a7ca-8677e4b9f241";
const FIXTURE: &str = include_str!("testdata/liquimetal-coating-recipient-root.mtg");

fn held_activation() -> crate::BuiltFixture {
    let coating = serde_json::from_str(include_str!("testdata/liquimetal-coating-printed.jsonl"))
        .expect("pinned Liquimetal Coating source");
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Liquimetal Coating",
            "Worms of the Earth",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &[coating],
    )
    .unwrap();
    let parsed = crate::parse_input(FIXTURE, "Liquimetal Coating root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    crate::execute::prefix_test_support::native_prefix(fixture, &input, 1).unwrap()
}

fn check_types(engine: &MagicEngine, has_artifact: bool) {
    let worms = object_in_zone(engine, WORMS, ZoneKind::Battlefield, None);
    let current = engine.current_characteristics(worms).unwrap();
    let types = &engine.card_pack().catalog().registries.card_types;
    assert!(
        current
            .type_line
            .card_types
            .contains(&types.id_for("Enchantment").unwrap())
    );
    assert_eq!(
        current
            .type_line
            .card_types
            .contains(&types.id_for("Artifact").unwrap()),
        has_artifact
    );
    assert_eq!(
        current.type_line.card_types.len(),
        if has_artifact { 2 } else { 1 },
        "Coating adds artifact without replacing or adding any other card type"
    );
}

fn equal_recipient_graphs(native: &MagicEngine, rebuilt: &MagicEngine, a: PlayerId, b: PlayerId) {
    for viewer in [a, b] {
        assert_eq!(
            native.semantic_reference_graph(viewer).unwrap(),
            rebuilt.semantic_reference_graph(viewer).unwrap()
        );
    }
}

#[test]
fn printed_coating_adds_artifact_to_enchantment_until_cleanup_in_both_roots() {
    let fixture = held_activation();
    let a = fixture.players["A"];
    let b = fixture.players["B"];
    let original = fixture.engine;
    check_types(&original, false);
    for viewer in [a, b] {
        let mut native = original.clone();
        let mut rebuilt = root(&original, viewer).expect("Coating held-activation root");
        check_types(&rebuilt, false);
        for _ in 0..2 {
            crate::player_view_sequence_tests::pass(&mut native);
            crate::player_view_sequence_tests::pass(&mut rebuilt);
            equal_recipient_graphs(&native, &rebuilt, a, b);
        }
        check_types(&native, true);
        check_types(&rebuilt, true);
        let reread = root(&native, viewer).expect("Coating applied-effect root");
        check_types(&reread, true);
        equal_recipient_graphs(&native, &reread, a, b);

        // From end step, the next cleanup removes the temporary type grant.
        // Bound the progression so a stalled priority or unresolved trigger fails.
        let mut expired = false;
        for _ in 0..12 {
            let worms = object_in_zone(&native, WORMS, ZoneKind::Battlefield, None);
            let current = native.current_characteristics(worms).unwrap();
            let types = &native.card_pack().catalog().registries.card_types;
            if !current
                .type_line
                .card_types
                .contains(&types.id_for("Artifact").unwrap())
            {
                expired = true;
                break;
            }
            crate::player_view_sequence_tests::pass(&mut native);
            crate::player_view_sequence_tests::pass(&mut rebuilt);
            equal_recipient_graphs(&native, &rebuilt, a, b);
        }
        assert!(expired, "temporary artifact type did not expire");
        check_types(&native, false);
        check_types(&rebuilt, false);
        let after_cleanup = root(&native, viewer).expect("post-cleanup root");
        check_types(&after_cleanup, false);
        equal_recipient_graphs(&native, &after_cleanup, a, b);
    }
}
