//! Independent roots for the packet's retained trigger and private-choice shapes.
use crate::player_view_retained_cost_tests::roots::truth;
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{MatchId, PlayerId};
use vizier_magic::{MagicCommand, MagicEngine};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn prefix(source: &str, stop: &str) -> MagicEngine {
    let source = format!("{}\n}}", source.rsplit_once(stop).unwrap().0);
    let compiler = CasePackCompiler::for_named_cards(&["Island"]).unwrap();
    let parsed = parse_input(&source, "Aura event recipient root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    result.fixture.engine
}

fn private_prefix(source: &str) -> MagicEngine {
    // Fixture execution deliberately refuses to end on an unanswered group.
    // Stop before resolution and submit the issued priority passes directly.
    let mut engine = prefix(source, "  A pass priority; B pass priority;");
    crate::player_view_sequence_tests::pass(&mut engine);
    crate::player_view_sequence_tests::pass(&mut engine);
    assert!(engine.pending_object_group_decision().is_some());
    engine
}

fn settle(engine: &mut MagicEngine, accept: bool) {
    for _ in 0..12 {
        if let Some(choice) = engine.pending_object_group_decision() {
            let objects = if accept {
                choice.candidates.first().copied().into_iter().collect()
            } else {
                Vec::new()
            };
            crate::player_view_sequence_tests::submit(
                engine,
                choice.player,
                MagicCommand::ChooseObjectGroup {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    objects,
                },
            );
        } else if !engine.project(PlayerId(1)).stack.is_empty() {
            crate::player_view_sequence_tests::pass(engine);
        } else {
            return;
        }
    }
    panic!("bounded Aura event settlement");
}

fn roots(label: &str, engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let mut hypothesis = truth(engine, &graph);
        // The source-left checkpoint returned the Aura to a hand. Assign its
        // unique current slot explicitly; this is test truth, not a public link.
        for snapshot in &graph.snapshots {
            if !matches!(
                snapshot.incarnation,
                vizier_magic::SemanticIncarnation::Departed(_)
            ) || snapshot.representation.is_token()
                || hypothesis.successors.contains_key(&snapshot.handle)
            {
                continue;
            }
            let visible = if snapshot.owner == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .find(|card| Some(card.definition) == snapshot.representation.card_definition())
                    .map(|card| card.handle)
            } else {
                graph
                    .visible_other_hands
                    .iter()
                    .find(|card| {
                        card.owner == snapshot.owner
                            && Some(card.definition) == snapshot.representation.card_definition()
                    })
                    .map(|card| card.handle)
            };
            if let Some(handle) = visible {
                hypothesis.successors.insert(snapshot.handle, handle);
                continue;
            }
            let cards = &hypothesis.hands[&snapshot.owner];
            if let Some(index) = cards.iter().position(|definition| {
                Some(*definition) == snapshot.representation.card_definition()
            }) {
                hypothesis.hidden_successors.insert(
                    snapshot.handle,
                    vizier_magic::SemanticHiddenCardSlot {
                        owner: snapshot.owner,
                        zone: vizier_magic::state::ZoneKind::Hand,
                        index: u32::try_from(index).unwrap(),
                    },
                );
            }
        }
        if graph.pending
            && graph
                .decision_control
                .is_some_and(|control| control.authority != viewer)
        {
            // semantic_pending_contract deliberately exports only a private-wait
            // marker to the nonacting recipient, never an executable choice.
            assert!(graph.pending_object_group.is_none());
            assert!(matches!(
                MagicEngine::from_semantic_graph(
                    MatchId([175; 16]),
                    [175; 32],
                    engine.card_pack().clone(),
                    &decoded,
                    &hypothesis
                ),
                Err(vizier_magic::SimulationError::IncompleteKnowledge)
            ));
            continue;
        }
        for accept in [false, true] {
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([175; 16]),
                [175; 32],
                engine.card_pack().clone(),
                &decoded,
                &hypothesis,
            )
            .unwrap_or_else(|error| panic!("{label}, viewer {viewer:?}: {error:?}"));
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
            let mut native = engine.clone();
            settle(&mut native, accept);
            settle(&mut root, accept);
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap(),
                native.semantic_reference_graph(viewer).unwrap()
            );
        }
    }
    if engine.pending_object_group_decision().is_some() {
        for accept in [false, true] {
            let mut resolved = engine.clone();
            settle(&mut resolved, accept);
            roots("resolved private choice", &resolved);
        }
    }
}

pub(crate) fn attachment_events_and_optional_hand_choices_rebuild_for_both_recipients() {
    roots(
        "death",
        &prefix(
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-death-token-lki-power.mtg"
            ),
            "  A pass priority; B pass priority;",
        ),
    );
    roots(
        "damage",
        &prefix(
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-damage-destroy-source-leaves.mtg"
            ),
            "  A pass priority; B pass priority;",
        ),
    );
    roots(
        "private",
        &private_prefix(include_str!(
            "../../../compliance/cases/foundation/05-effects/optional-private-discard-declines.mtg"
        )),
    );
    roots(
        "land-only",
        &private_prefix(include_str!(
            "../../../compliance/cases/foundation/05-effects/optional-private-discard-land-only.mtg"
        )),
    );
}
