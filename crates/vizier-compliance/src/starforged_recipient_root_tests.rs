//! Printed Gift target and delivery through owner and observer recipient roots.
use super::new_print_recipient_support_tests::root;
use vizier_magic::{Target, state::ObjectRole};

const SOURCE: &str = include_str!("../../../compliance/cases/foundation/02-casting/gift-fish.mtg");

#[test]
fn promised_starforged_only_targets_own_creature_and_delivers_fish_from_both_roots() {
    let source = serde_json::from_str(include_str!(
        "testdata/printed-recipient-roots/starforged.jsonl"
    ))
    .unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &["Starforged Sword", "Storm Crow"],
        &[source],
    )
    .unwrap();
    let parsed = crate::parse_input(SOURCE, "printed Starforged").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    // The promise and order are committed; the entry trigger still needs its target.
    let fixture = crate::execute::prefix_test_support::native_prefix(fixture, &input, 2).unwrap();
    let a = fixture.players["A"];
    let b = fixture.players["B"];
    let original = fixture.engine;
    assert_eq!(original.pending_target_decision().unwrap().player, a);
    // Only A receives the target menu. B's view is a private wait and must
    // refuse reconstruction rather than inventing A's target choice.
    let waiting = original.semantic_reference_graph(b).unwrap();
    assert!(waiting.pending && waiting.pending_targets.is_none());
    assert!(matches!(
        root(&original, b),
        Err(vizier_magic::SimulationError::IncompleteKnowledge)
    ));
    let mut baseline = original.clone();
    let mut owner_root = root(&original, a).expect("Starforged chooser root");
    for engine in [&mut baseline, &mut owner_root] {
        let decision = engine.pending_target_decision().expect("attachment target");
        assert_eq!(decision.player, a);
        let [Target::Object(host)] = decision.groups[0].legal_targets.as_slice() else {
            panic!("only the controlled creature is a legal attachment target");
        };
        let role = &engine.state().objects().get(*host).unwrap().role;
        assert!(matches!(role, ObjectRole::Permanent(permanent) if permanent.base_controller == a));
        let answer = decision.choose_single(Target::Object(*host)).unwrap();
        crate::player_view_sequence_tests::submit(engine, a, answer);
    }
    for recipient in [a, b] {
        assert_eq!(
            baseline.semantic_reference_graph(recipient).unwrap(),
            owner_root.semantic_reference_graph(recipient).unwrap()
        );
    }
    // Once A has committed the public target, either recipient can rebuild
    // independently before the two pending triggers resolve.
    for viewer in [a, b] {
        let mut native = baseline.clone();
        let mut rebuilt = root(&baseline, viewer).expect("post-target Starforged root");
        for engine in [&mut native, &mut rebuilt] {
            for _ in 0..4 {
                crate::player_view_sequence_tests::pass(engine);
            }
            let graph = engine.semantic_reference_graph(a).unwrap();
            let own_crow = graph
                .battlefield
                .iter()
                .find(|row| {
                    row.owner == a
                        && row.representation.card_definition()
                            == engine.card_pack().id_for_name("Storm Crow")
                })
                .unwrap();
            let enemy_crow = graph
                .battlefield
                .iter()
                .find(|row| {
                    row.owner == b
                        && row.representation.card_definition()
                            == engine.card_pack().id_for_name("Storm Crow")
                })
                .unwrap();
            assert_eq!(own_crow.characteristics.power.unwrap().get(), 4);
            assert_eq!(own_crow.characteristics.toughness.unwrap().get(), 5);
            assert_eq!(enemy_crow.characteristics.power.unwrap().get(), 1);
            let fish = graph
                .battlefield
                .iter()
                .find(|row| row.representation.is_token())
                .expect("promised Fish");
            assert_eq!(fish.owner, b);
            assert_eq!(fish.characteristics.controller, Some(b));
            assert_eq!(fish.characteristics.power.unwrap().get(), 1);
            assert_eq!(fish.characteristics.toughness.unwrap().get(), 1);
            assert!(fish.permanent.as_ref().unwrap().tapped);
        }
        for recipient in [a, b] {
            assert_eq!(
                native.semantic_reference_graph(recipient).unwrap(),
                rebuilt.semantic_reference_graph(recipient).unwrap()
            );
        }
    }
}

#[test]
fn printed_gift_decline_and_opposing_target_refusal_remain_distinct() {
    let declined = include_str!(
        "../../../compliance/cases/foundation/02-casting/gift-starforged-declined.mtg"
    )
    .replace("tags = [", "tags = [\"boundary:recipient-root-order\", ");
    let rejected = include_str!(
        "../../../compliance/cases/foundation/02-casting/gift-starforged-opponent-refused.mtg"
    )
    .replace("tags = [", "tags = [\"boundary:recipient-root-order\", ");
    let source = serde_json::from_str(include_str!(
        "testdata/printed-recipient-roots/starforged.jsonl"
    ))
    .unwrap();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &[declined.as_bytes(), rejected.as_bytes()],
        &[source],
    )
    .unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = run(declined.as_bytes(), "Starforged gift declined", path);
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let output = String::from_utf8_lossy(&result.output);
        for fact in include_str!(
            "../../../compliance/cases/foundation/02-casting/gift-starforged-declined.check"
        )
        .lines()
        .filter(|line| line.contains(" = "))
        {
            assert!(
                crate::player_view_retained_cost_tests::private_fact_matches(&output, fact.trim()),
                "missing {fact}: {output}"
            );
        }
        let result = run(rejected.as_bytes(), "Starforged opposing target", path);
        assert_eq!(
            result.code,
            1,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
    }
}
