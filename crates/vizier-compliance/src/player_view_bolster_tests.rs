//! Bolster uses the existing recipient resolution choice and counter proposal owners.
use crate::player_view_sequence_tests::{checkpoint, pass, rebuild, submit};
use vizier_magic::MagicEngine;

pub(super) fn assert_bolster_contract() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/bolster/activation-reselects", 0),
        ("foundation/bolster/current-toughness", 0),
        ("foundation/bolster/entry-trigger", 0),
        ("foundation/bolster/least-controlled", 0),
        ("foundation/bolster/life-gain-empty", 0),
        ("foundation/bolster/no-creatures", 0),
        ("foundation/bolster/reject-higher", 1),
        ("foundation/bolster/ties", 0),
    ]);
}

fn held_spell() -> MagicEngine {
    // The root proof needs life gain before the pending bolster choice.
    // This exact hypothetical source predates the printed corpus replacement.
    let original = include_str!("testdata/bolster-root-life-original.mtg");
    assert!(original.contains("Bolster 3."));
    let source = original.replace("Bolster 3.", "You gain 4 life. Bolster 2.");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap();
    let parsed = crate::parse_input(&source, "bolster root.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
        input.actions[0].kind.as_mut()
    else {
        panic!("foundation starts with a cast");
    };
    cast.hold = true;
    let fixture = crate::build_fixture(&input, pack).unwrap();
    for viewer in fixture.engine.players() {
        let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
        rebuild(&fixture.engine, &graph).expect("initial independent bolster root");
    }
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    assert!(executed.report.replay_checked);
    executed.fixture.engine
}

pub(super) fn choice_rebuilds_without_repeating_life_gain() {
    let mut engine = held_spell();
    for viewer in engine.players() {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        rebuild(&engine, &graph).expect("independent cast bolster root");
    }
    pass(&mut engine);
    pass(&mut engine);
    let pending = engine
        .pending_object_choice_decision()
        .expect("bolster choice");
    assert_eq!(pending.candidates.len(), 1);
    assert_eq!(
        engine.state().active_instance().players[&pending.player]
            .life
            .get(),
        24
    );
    for viewer in engine.players() {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let bytes = vizier_magic_wire::encode_reference_graph(&graph).unwrap();
        assert_eq!(
            vizier_magic_wire::decode_reference_graph(&bytes, engine.card_pack()).unwrap(),
            graph
        );
        if viewer != pending.player {
            assert!(graph.pending_object_choice.is_none());
            continue;
        }
        let mut root = rebuild(&engine, &graph).expect("independent pending bolster root");
        let mut native = checkpoint(&engine);
        for position in [&mut native, &mut root] {
            let choice = position.pending_object_choice_decision().unwrap();
            let object = choice.candidates[0];
            submit(position, choice.player, choice.choose(object).unwrap());
            assert!(position.pending_object_choice_decision().is_none());
            assert_eq!(
                position.state().active_instance().players[&choice.player]
                    .life
                    .get(),
                24
            );
            assert_eq!(
                position
                    .current_characteristics(object)
                    .unwrap()
                    .toughness
                    .unwrap()
                    .get(),
                4
            );
        }
        for recipient in engine.players() {
            let final_graph = native.semantic_reference_graph(recipient).unwrap();
            assert_eq!(
                root.semantic_reference_graph(recipient).unwrap(),
                final_graph
            );
            rebuild(&native, &final_graph).expect("independent resolved bolster root");
        }
    }
}
