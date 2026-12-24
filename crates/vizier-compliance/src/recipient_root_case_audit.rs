//! Focused compliance support for recipient-root hand and offer order invariance.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_magic::{
    HypotheticalPosition, MagicEngine, PlayerView, SemanticRootHypothesis, SimulationError,
    ViewerProjection,
};

use crate::ComplianceError;

pub(super) fn check(
    engine: &MagicEngine,
    player_view: &PlayerView,
    projection: &ViewerProjection,
) -> Result<(), ComplianceError> {
    let original = player_view.recipient().graph();
    // Keep the hypothesis fixed when changing the row order: rebuilding both
    // in the same order would conceal a positional hand binder.
    let mut graph = original.clone();
    graph.recipient_hand.reverse();
    if let Some(payment) = graph.pending_payment.as_mut() {
        payment.offered_sources.reverse();
        payment.offered_special_sources.reverse();
        payment.offered_sacrifices.reverse();
    }
    let hypothesis = known_hypothesis(engine, player_view, projection)?;

    vizier_magic::fault_capture::arm();
    let root = HypotheticalPosition::from_recipient_graph(
        engine.card_pack().clone(),
        &graph,
        &hypothesis,
        [0x85; 32],
    );
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    // The other recipient waits without an executable private continuation.
    // Its wire view was checked by the boundary; the independent root must
    // preserve the explicit refusal rather than inventing that continuation.
    if graph.is_private_wait_for(graph.viewer) {
        return if root.is_err_and(|error| error == SimulationError::IncompleteKnowledge) {
            Ok(())
        } else {
            Err(ComplianceError::fault(
                "recipient-root-order private wait did not refuse incomplete knowledge",
            ))
        };
    }
    let root = root.map_err(|error| {
        ComplianceError::fault(format!(
            "recipient root rebuild for {} at revision {}: {error:?}; context: {:?} {:?}",
            original.viewer.0,
            engine.state().revision().0,
            notes.subject,
            notes.site
        ))
    })?;
    vizier_magic::fault_capture::arm();
    let exported = root.recipient_graph(original.viewer);
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    let mut rebuilt = exported.map_err(|error| {
        ComplianceError::fault(format!(
            "recipient root export for {} at revision {}: {error:?}; context: {:?} {:?}",
            original.viewer.0,
            engine.state().revision().0,
            notes.subject,
            notes.site
        ))
    })?;
    let mut expected = original.clone();
    rebuilt.recipient_hand.sort_by_key(|card| card.handle);
    expected.recipient_hand.sort_by_key(|card| card.handle);
    for graph in [&mut rebuilt, &mut expected] {
        if let Some(payment) = graph.pending_payment.as_mut() {
            payment.offered_sources.sort_by_key(|offer| {
                (
                    offer.source,
                    offer.ability_ordinal,
                    offer.mana_kind,
                    offer.sacrifice,
                )
            });
            payment
                .offered_special_sources
                .sort_by_key(|offer| (offer.effect, offer.mana_kind));
            payment.offered_sacrifices.sort();
        }
    }
    if rebuilt != expected {
        let (rebuilt, expected) = (format!("{rebuilt:#?}"), format!("{expected:#?}"));
        let change = rebuilt
            .lines()
            .zip(expected.lines())
            .enumerate()
            .find(|(_, (rebuilt, expected))| rebuilt != expected);
        let place = change.map(|(line, _)| enclosing_fields(&expected, line));
        return Err(ComplianceError::fault(format!(
            "recipient root changed permitted graph facts (line, rebuilt, expected): {change:?} in {place:?}"
        )));
    }
    Ok(())
}

/// The fields that hold one line of an indented dump, outermost first.
fn enclosing_fields(dump: &str, line: usize) -> String {
    let lines: Vec<&str> = dump.lines().take(line + 1).collect();
    let depth = |text: &str| text.len() - text.trim_start().len();
    let mut within = lines.last().map_or(0, |text| depth(text));
    let mut fields = Vec::new();
    for text in lines.iter().rev() {
        if depth(text) < within {
            within = depth(text);
            fields.push(text.trim());
        }
    }
    fields.reverse();
    fields.join(" ")
}

pub(crate) fn known_hypothesis(
    engine: &MagicEngine,
    player_view: &PlayerView,
    projection: &ViewerProjection,
) -> Result<SemanticRootHypothesis, ComplianceError> {
    let original = player_view.recipient().graph();
    let mut hypothesis = SemanticRootHypothesis {
        // Earlier sealed answers can be sampled without knowing which cards
        // the other player chose. Their choices are private until committed.
        concealed_group_seed: Some([0x85; 32]),
        rights: engine
            .recipient_hidden_rights(original.viewer)
            .map_err(|error| {
                ComplianceError::fault(format!("recipient-root-order rights: {error:?}"))
            })?,
        ..SemanticRootHypothesis::default()
    };
    for player in engine.players() {
        let (library, player_hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(
            player,
            if player == original.viewer {
                original
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                player_hand
            },
        );
    }
    for player in &original.players {
        if player.id == original.viewer || player.outside_game == 0 {
            continue;
        }
        // The audit makes an explicit hypothesis for hidden inventory. Its
        // identities stay in the hypothesis and out of the recipient graph.
        let owner_graph = engine
            .semantic_reference_graph(player.id)
            .map_err(|error| {
                ComplianceError::fault(format!(
                    "recipient-root-order outside-game inventory: {error:?}"
                ))
            })?;
        hypothesis
            .outside_game
            .insert(player.id, owner_graph.recipient_outside_game);
    }

    let successors = engine
        .recipient_audit_successors(projection, player_view)
        .map_err(|error| {
            ComplianceError::fault(format!("recipient-root-order successors: {error:?}"))
        })?;

    hypothesis.library_mill_receipt = engine
        .recipient_audit_library_mill(projection, player_view)
        .map_err(|error| {
            ComplianceError::fault(format!("recipient-root-order library mill: {error:?}"))
        })?;
    hypothesis.milled_selection_receipt = engine
        .recipient_audit_milled_selection(projection, player_view)
        .map_err(|error| {
            ComplianceError::fault(format!("recipient-root-order mill selection: {error:?}"))
        })?;
    hypothesis.opaque_cards = successors.opaque_cards;
    hypothesis.successors = successors.successors;
    hypothesis.successor_chains = successors.successor_chains;
    hypothesis.indirect_successors = successors.indirect_successors;
    hypothesis.hidden_successors = successors.hidden_successors;
    hypothesis.retired_successors = successors.retired_successors;
    hypothesis.concealed_progress = successors.concealed_progress;

    Ok(hypothesis)
}
