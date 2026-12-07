//! Private checkpoints and recipient bytes preserve a partially answered batch.
use crate::legend_wire_support as support;
use crate::{MagicEngine, MagicOutcome, decode_checkpoint_bytes, encode_checkpoint_bytes};
use vizier_core::{MatchId, PlayerId};
use vizier_magic::{AnalysisHandle, SemanticIncarnation, SemanticRootHypothesis};

fn batch_root() -> MagicEngine {
    let scenario = support::duplicate_legend_choice(49);
    let engine = scenario.engine;
    let mut graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    // Author a fresh public position with the same pair under the other
    // controller. Each new row has its own incarnation; no match is edited.
    for (offset, mut row) in graph.battlefield.clone().into_iter().enumerate() {
        row.handle = AnalysisHandle(1_000 + u64::try_from(offset).unwrap());
        row.incarnation = SemanticIncarnation::Present(row.handle);
        row.owner = PlayerId(2);
        row.characteristics.controller = Some(PlayerId(2));
        row.permanent.as_mut().unwrap().base_controller = PlayerId(2);
        graph.battlefield.push(row);
    }
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(PlayerId(1)).unwrap(),
        ..SemanticRootHypothesis::default()
    };
    hypothesis.hands.insert(
        PlayerId(1),
        vec![
            scenario.pack.id_for_oracle(support::KASIMIR).unwrap(),
            scenario.pack.id_for_oracle(support::CLONE).unwrap(),
        ],
    );
    hypothesis.hands.insert(
        PlayerId(2),
        vec![scenario.pack.id_for_oracle(support::CLONE).unwrap(); 4],
    );
    hypothesis.libraries.insert(PlayerId(1), Vec::new());
    hypothesis.libraries.insert(PlayerId(2), Vec::new());
    MagicEngine::from_semantic_graph(
        MatchId([49; 16]),
        [50; 32],
        scenario.pack,
        &graph,
        &hypothesis,
    )
    .unwrap()
}

#[test]
fn partial_legend_batch_roundtrips_private_and_recipient_bytes() {
    let mut engine = batch_root();
    let choice = engine.pending_object_choice_decision().unwrap();
    let action = choice.choose(choice.candidates[0]).unwrap();
    let meta = support::decision_meta(&engine, choice.player);
    let first = engine.submit_tracked(meta, action.clone());
    assert!(
        matches!(first.outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{:?}",
        first.outcome
    );
    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).unwrap();
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    let retry = restored.submit_tracked(meta, action);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, first.outcome);
    let graph = restored.semantic_reference_graph(PlayerId(2)).unwrap();
    assert_eq!(graph.pending_legend_rule.as_ref().unwrap().chosen.len(), 1);
    let graph_bytes = crate::encode_reference_graph(&graph).unwrap();
    assert_eq!(
        crate::decode_reference_graph(&graph_bytes, engine.card_pack()).unwrap(),
        graph
    );
    let choice = restored.pending_object_choice_decision().unwrap();
    let action = choice.choose(choice.candidates[1]).unwrap();
    let meta = support::decision_meta(&restored, choice.player);
    let expected = engine.submit(meta, action.clone());
    assert!(
        matches!(expected, MagicOutcome::Committed(_)),
        "{expected:?}"
    );
    assert_eq!(restored.submit(meta, action), expected);
    assert_eq!(
        encode_checkpoint_bytes(&restored),
        encode_checkpoint_bytes(&engine)
    );
}
