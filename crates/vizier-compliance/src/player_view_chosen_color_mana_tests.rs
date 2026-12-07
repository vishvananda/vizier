//! Recorded choices, mana payment and land entry are exercised through both adapters.
use crate::player_view_retained_cost_tests::{compare_cases, roots::truth};
use vizier_core::{MatchId, PlayerId};
use vizier_magic::MagicEngine;
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

pub(crate) fn chosen_color_mana_foundation_agrees_through_player_view() {
    compare_cases(&[
        ("foundation/04-mana/recorded-color-white", 0),
        ("foundation/04-mana/recorded-color-single-unit", 1),
        ("foundation/04-mana/recorded-color-blue", 0),
        ("foundation/04-mana/recorded-color-black", 0),
        ("foundation/04-mana/recorded-color-red", 0),
        ("foundation/04-mana/recorded-color-green", 0),
        ("foundation/04-mana/recorded-color-independent-land", 0),
        ("foundation/04-mana/recorded-color-other-color-rejected", 1),
        (
            "foundation/04-mana/recorded-color-absent-produces-nothing",
            1,
        ),
    ]);
}

pub(crate) fn land_entry_choice_and_recorded_color_roundtrip_at_each_boundary() {
    let source = include_str!(
        "../../../compliance/cases/foundation/04-mana/recorded-color-independent-land.mtg"
    );
    let compiler = crate::CasePackCompiler::new().unwrap();
    let parsed = crate::parse_input(source, "recorded color boundaries").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let original = crate::elaborate_input(parsed, &pack).unwrap();
    // Committed artifact, suspended land entry, committed land, the untap,
    // each production and each paid spell.
    for count in 2..=original.actions.len() {
        let mut input = original.clone();
        input.actions.truncate(count);
        let executed =
            crate::execute_fixture(crate::build_fixture(&input, pack.clone()).unwrap(), &input)
                .unwrap();
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "{count}: {:?}",
            executed.report
        );
        let engine = executed.fixture.engine;
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine
                .semantic_reference_graph(viewer)
                .unwrap_or_else(|error| panic!("boundary {count}, {viewer:?}: {error:?}"));
            if viewer == PlayerId(2) {
                assert_eq!(graph.visible_other_hands.len(), usize::from(count == 3));
                if count == 3 {
                    assert_eq!(
                        graph.visible_other_hands[0].handle,
                        graph.pending_entry_values.as_ref().unwrap().spell
                    );
                }
            }
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([119; 16]),
                [119; 32],
                engine.card_pack().clone(),
                &decoded,
                &truth(&engine, &graph),
            )
            .unwrap_or_else(|error| panic!("root boundary {count}, {viewer:?}: {error:?}"));
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
            let bytes = vizier_magic_wire::encode_checkpoint_bytes(&engine);
            let mut native =
                vizier_magic_wire::decode_checkpoint_bytes(&bytes, engine.card_pack().clone())
                    .unwrap();
            assert_eq!(native.serialization_record(), engine.serialization_record());
            if count == 3 {
                let mut forged = graph.clone();
                forged.pending_entry_values.as_mut().unwrap().land_play = false;
                assert!(
                    MagicEngine::from_semantic_graph(
                        MatchId([120; 16]),
                        [120; 32],
                        engine.card_pack().clone(),
                        &forged,
                        &truth(&engine, &graph)
                    )
                    .is_err()
                );
                resume_land_choice(&mut native);
                resume_land_choice(&mut root);
                for recipient in [PlayerId(1), PlayerId(2)] {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
    }
}

fn resume_land_choice(engine: &mut MagicEngine) {
    use vizier_core::{ActorId, ClientCommandId};
    use vizier_magic::state::ModeId;
    use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};
    let pending = engine.pending_mode_decision().unwrap();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        actor: ActorId(u64::from(pending.player.0)),
        player: pending.player,
        command_id: engine.pending_command_id().unwrap_or(ClientCommandId(900)),
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let mut command = MagicCommand::ChooseModes {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        modes: vec![ModeId(0)],
    };
    let hash = engine.state().canonical_hash();
    assert!(matches!(
        engine.submit(meta, command.clone()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.state().canonical_hash(), hash);
    let mut stale = command.clone();
    if let MagicCommand::ChooseModes {
        decision_revision,
        modes,
        ..
    } = &mut stale
    {
        *decision_revision = vizier_core::StateRevision(pending.expected_revision.0 - 1);
        *modes = vec![ModeId(5)];
    }
    assert!(matches!(
        engine.submit(meta, stale),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.state().canonical_hash(), hash);
    if let MagicCommand::ChooseModes { modes, .. } = &mut command {
        *modes = vec![ModeId(5)];
    }
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
}

pub(crate) fn assert_manual_mana_contract() {
    crate::hybrid_card_packet_tests::morselhoarder_entry_and_each_color_require_one_counter_per_activation();
    chosen_color_mana_foundation_agrees_through_player_view();
    land_entry_choice_and_recorded_color_roundtrip_at_each_boundary();
}
