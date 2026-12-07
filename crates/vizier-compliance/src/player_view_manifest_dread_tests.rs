//! The private inspected window uses the same production continuation for both recipients.
use crate::player_view_retained_cost_tests::compare_cases;

#[test]
fn manifest_dread_choice_turn_up_and_source_lifecycle_agree_through_player_view() {
    compare_cases(&[
        ("foundation/05-effects/manifest-dread-activated", 0),
        ("foundation/05-effects/manifest-dread-choose-second", 0),
        ("foundation/05-effects/manifest-dread-choose-top", 0),
        ("foundation/05-effects/manifest-dread-creature-turn-up", 0),
        ("foundation/05-effects/manifest-dread-empty-library", 0),
        ("foundation/05-effects/manifest-dread-near-miss-manifest", 0),
        (
            "foundation/05-effects/manifest-dread-noncreature-cannot-turn-up",
            1,
        ),
        ("foundation/05-effects/manifest-dread-nonpermanent-only", 0),
        ("foundation/05-effects/manifest-dread-single-card", 0),
        ("foundation/05-effects/manifest-dread-source-dies", 0),
        ("foundation/05-effects/manifest-dread-source-enters", 0),
    ]);
}

#[test]
fn manifest_dread_private_choice_reconstructs_an_independent_recipient_root() {
    use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
    use vizier_magic::{
        AbilityActivation, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
        MagicOutcome, SemanticRootHypothesis,
    };
    use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};
    let source = include_str!("testdata/manifest-dread-activated-original.mtg");
    let parsed = crate::parse_input(source, "manifest dread root").unwrap();
    let pack = crate::CasePackCompiler::for_named_cards(&[])
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut engine = crate::build_fixture(&input, pack).unwrap().engine;
    let flow = engine.state().active_flow_context().unwrap();
    let source = flow
        .objects_in(
            flow.location(vizier_magic::state::ZoneKind::Battlefield, None)
                .unwrap(),
        )
        .unwrap()[0];
    for (number, command) in [
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        MagicCommand::PassPriority,
        MagicCommand::PassPriority,
    ]
    .into_iter()
    .enumerate()
    {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(number as u64 + 1),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, command);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(engine.project(PlayerId(1)).object_choice.is_some());
    assert!(engine.project(PlayerId(2)).object_choice.is_none());
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let mut hypothesis = SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        for player in engine.players() {
            let (library, hand) = engine.hidden_zone_cards(player);
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(
                player,
                if player == viewer {
                    graph
                        .recipient_hand
                        .iter()
                        .map(|card| card.definition)
                        .collect()
                } else {
                    hand
                },
            );
        }
        let result = MagicEngine::from_semantic_graph(
            MatchId([176; 16]),
            [176; 32],
            engine.card_pack().clone(),
            &decoded,
            &hypothesis,
        );
        if viewer == PlayerId(1) {
            let rebuilt = result.expect("chooser retains the exact private continuation");
            assert_eq!(rebuilt.semantic_reference_graph(viewer).unwrap(), graph);
        } else {
            // The other recipient has no decision rights or inspected window.
            // A sampled library must not invent the chooser's private cursor.
            assert!(graph.pending && graph.pending_object_choice.is_none());
            assert!(graph.visible_library.is_empty());
            assert!(matches!(
                result,
                Err(vizier_magic::SimulationError::IncompleteKnowledge)
            ));
        }
    }
}

#[test]
fn original_direct_activated_manifest_dread_remains_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "original tap ability that directly manifests dread",
        include_bytes!("testdata/manifest-dread-activated-original.mtg"),
        include_str!("testdata/manifest-dread-activated-original.check"),
    )]);
}
