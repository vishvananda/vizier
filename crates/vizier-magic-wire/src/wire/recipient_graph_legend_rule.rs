//! Recipient-bound complete legend-rule candidate sets.
use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingLegendRule};

use super::{Wired, invalid, nonzero, proto};

fn validate(candidates: &[u64], chosen: &[u64]) -> Wired<()> {
    if candidates.len() < 2
        || candidates.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
        || candidates.contains(&0)
        || candidates.iter().collect::<BTreeSet<_>>().len() != candidates.len()
    {
        return Err(invalid("graph.pending_legend_rule.candidates"));
    }
    if chosen.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
        || chosen.contains(&0)
        || chosen.iter().collect::<BTreeSet<_>>().len() != chosen.len()
        || chosen.iter().any(|handle| candidates.contains(handle))
    {
        return Err(invalid("graph.pending_legend_rule.chosen"));
    }
    Ok(())
}

pub(super) fn encode(value: &SemanticPendingLegendRule) -> Wired<proto::PendingLegendRule> {
    let candidates = value
        .candidates
        .iter()
        .map(|handle| handle.0)
        .collect::<Vec<_>>();
    let chosen = value
        .chosen
        .iter()
        .map(|handle| handle.0)
        .collect::<Vec<_>>();
    validate(&candidates, &chosen)?;
    nonzero(
        u64::from(value.command_player.0),
        "graph.pending_legend_rule.command_player",
    )?;
    nonzero(
        u64::from(value.decision_player.0),
        "graph.pending_legend_rule.decision_player",
    )?;
    Ok(proto::PendingLegendRule {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        candidates,
        chosen,
        prior_protections: super::destruction_protection::encode_answers(&value.prior_protections)?,
    })
}

pub(super) fn decode(value: proto::PendingLegendRule) -> Wired<SemanticPendingLegendRule> {
    validate(&value.candidates, &value.chosen)?;
    nonzero(
        u64::from(value.command_player),
        "graph.pending_legend_rule.command_player",
    )?;
    nonzero(
        u64::from(value.decision_player),
        "graph.pending_legend_rule.decision_player",
    )?;
    Ok(SemanticPendingLegendRule {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        candidates: value.candidates.into_iter().map(AnalysisHandle).collect(),
        chosen: value.chosen.into_iter().map(AnalysisHandle).collect(),
        prior_protections: super::destruction_protection::decode_answers(value.prior_protections)?,
    })
}

/// Both pending candidates and earlier public answers name live battlefield rows.
pub(super) fn validate_bindings(graph: &vizier_magic::SemanticReferenceGraph) -> Wired<()> {
    if let Some(choice) = &graph.pending_legend_rule
        && choice
            .candidates
            .iter()
            .chain(&choice.chosen)
            .any(|handle| !graph.battlefield.iter().any(|row| row.handle == *handle))
    {
        return Err(invalid("graph.pending_legend_rule.binding"));
    }
    Ok(())
}
