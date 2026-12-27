//! Historical relations use production kinds and endpoint validation. Endpoints for the snapshot object
//! bind that selected snapshot, including while its live incarnation still exists.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{SemanticObjectReference, SimulationError};
use crate::MagicEngine;
use crate::state::{ObjectReference, RelationEndpoint, RelationSnapshot};

pub type SemanticRelationSnapshot = RelationSnapshot<SemanticObjectReference>;

pub(super) fn map(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    handle: SemanticObjectReference,
    relations: &[RelationSnapshot],
    mut reference: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<Vec<SemanticRelationSnapshot>, SimulationError> {
    if relations.len() > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    let mut mapped = relations
        .iter()
        .map(|relation| {
            let own = RelationEndpoint::Object(object);
            if relation.from == relation.to
                || (relation.from != own && relation.to != own)
                || !crate::state::relation_endpoints_match(
                    relation.kind,
                    relation.from,
                    relation.to,
                )
            {
                return Err(SimulationError::InvalidObservation);
            }
            relation.try_map_endpoints(|endpoint| match endpoint {
                RelationEndpoint::Object(endpoint) if *endpoint == object => {
                    Ok(RelationEndpoint::Object(handle))
                }
                RelationEndpoint::Object(object) => Ok(RelationEndpoint::Object(reference(
                    &ObjectReference::Live(*object),
                )?)),
                RelationEndpoint::Player(player)
                    if engine.rules_query().player(*player).is_some() =>
                {
                    Ok(RelationEndpoint::Player(*player))
                }
                // No current production relation kind permits these endpoint forms.
                // They must not expose raw component, region or effect identities.
                RelationEndpoint::Component(_)
                | RelationEndpoint::Player(_)
                | RelationEndpoint::Team(_)
                | RelationEndpoint::Region(_)
                | RelationEndpoint::Effect(_) => Err(SimulationError::IncompleteKnowledge),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    // A retained vector is an ordered observation, including repeated occurrences.
    // Only current relationships normalize away reconstruction arena placement.
    match handle {
        SemanticObjectReference::Present(_) => {
            mapped.sort_by_key(|relation| (kind_order(relation.kind), relation.from, relation.to));
        }
        SemanticObjectReference::Snapshot(_) => {}
    }
    Ok(mapped)
}

/// Bound traversal before reusing the production attachment/combat capture owner.
pub(super) fn live(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
) -> Result<Vec<RelationSnapshot>, SimulationError> {
    let game = engine.rules_query().active_game();
    if engine.state.relations().len() > 1024 || game.flows.len() > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    let mut work = 0usize;
    for (_, flow) in game.flows.iter() {
        if let Some(combat) = &flow.combat {
            work = work.saturating_add(combat.blockers.len());
            if work > 1024 {
                return Err(SimulationError::WorkBudget);
            }
            for assignment in &combat.blockers {
                work = work.saturating_add(assignment.attackers.len());
                if work > 1024 {
                    return Err(SimulationError::WorkBudget);
                }
            }
        }
    }
    let relations = crate::state::relation_snapshots(&engine.state, object);
    if relations.len() > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    Ok(relations)
}

/// Relation identity order is independent of the reconstruction arena's slots.
pub(super) const fn kind_order(kind: crate::state::RelationKind) -> u8 {
    use crate::state::RelationKind;
    match kind {
        RelationKind::Attachment => 0,
        RelationKind::Paired => 1,
        RelationKind::Protector => 2,
        RelationKind::Goad => 3,
        RelationKind::Creator => 4,
        RelationKind::CombatOpponent => 5,
        RelationKind::CombatBandmate => 6,
        RelationKind::CombatAttacking => 7,
        RelationKind::CombatBlocking => 8,
        RelationKind::RingBearer => 9,
        RelationKind::AttackingPlayer => 10,
        RelationKind::Goaded => 11,
    }
}
