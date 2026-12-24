//! Recipient quotes for assigning floating mana to locked cost components.

use std::collections::BTreeMap;

use super::{PaymentOutcomeScope, PaymentPlanningLimits, SemanticSearchRequest, SimulationError};
use crate::CardPack;
use crate::game::in_flight::InFlightStage;
use crate::state::{CostComponentId, ManaKind};

/// A cast can spend floating mana at this pool index on the named cost
/// component, using its original kind or a currently allowed substitution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotedFloatingManaAssignment {
    pub unit: u32,
    pub requirement: CostComponentId,
    pub as_kind: ManaKind,
    pub amount: i64,
}

/// Quote assignments from the viewer's independent payment root.
///
/// # Errors
/// Requires an open cast payment with sufficient recipient facts and no
/// preceding simulation actions.
pub fn quote_floating_mana_assignments(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
) -> Result<Vec<QuotedFloatingManaAssignment>, SimulationError> {
    use crate::game::in_flight::InFlightSubject;
    if !request.prefix.is_empty() {
        return Err(SimulationError::InvalidAction);
    }
    let limits = PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..PaymentPlanningLimits::default()
    };
    let (root, _) = super::recipient_payment::materialize_position(pack, request, limits)?;
    let engine = root.engine();
    let cursor = engine
        .in_flight
        .as_ref()
        .filter(|cursor| {
            matches!(
                cursor.subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            ) && cursor.assist.is_none()
                && engine.decision_authority(cursor.decision_player) == Some(request.graph.viewer)
        })
        .ok_or(SimulationError::InvalidAction)?;
    let player = engine
        .player(cursor.decision_player)
        .ok_or(SimulationError::InvalidAction)?;
    let (requirements, _) = engine
        .pending_payment_requirements()
        .ok_or(SimulationError::InvalidAction)?;
    let permissions = engine
        .pending_cast_mana_spend_permissions(cursor)
        .ok_or(SimulationError::InvalidAction)?;
    let spend_kind = engine.mana_spend_kind_for_subject(cursor.subject);
    let constraint = engine.variable_mana_constraint(cursor.subject);
    let mut assignments = Vec::new();
    for unit in engine.choosable_floating() {
        let mana = &player.mana[unit as usize];
        for (component, &requirement) in requirements.iter().enumerate() {
            let kinds = crate::game::mana::floating_assignment_kinds(
                mana,
                requirement,
                component,
                &spend_kind,
                &permissions,
                constraint,
                crate::game::mana::has_colorless(&requirements),
            );
            let amount = crate::game::payment_requirement::requirement_amount(requirement).get();
            let requirement = CostComponentId(
                u32::try_from(component).map_err(|_| SimulationError::InvalidAction)?,
            );
            assignments.extend(
                kinds
                    .into_iter()
                    .map(|as_kind| QuotedFloatingManaAssignment {
                        unit,
                        requirement,
                        as_kind,
                        amount,
                    }),
            );
        }
    }
    Ok(assignments)
}

/// Returns the unique permitted substitution for each floating mana kind that
/// needs one to pay the restricted component. The receipt still records the
/// original mana. An ambiguous substitution has no entry in the result.
///
/// # Errors
/// Rejects invalid roots and payments that are not already open for the viewer
/// or would have to complete staged mana activations first.
pub fn quote_restricted_mana_conversions(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
) -> Result<BTreeMap<(CostComponentId, ManaKind), ManaKind>, SimulationError> {
    if !request.prefix.is_empty() {
        return Err(SimulationError::InvalidAction);
    }
    let limits = PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..PaymentPlanningLimits::default()
    };
    let (root, _) = super::recipient_payment::materialize_position(pack, request, limits)?;
    let engine = root.engine();
    let cursor = engine
        .in_flight
        .as_ref()
        .filter(|cursor| {
            matches!(cursor.stage, InFlightStage::Payment(_))
                && cursor.activated_mana_abilities.is_empty()
                && cursor.activated_special_mana.is_empty()
                && engine.decision_authority(cursor.decision_player) == Some(request.graph.viewer)
        })
        .ok_or(SimulationError::InvalidAction)?;
    let Some((index, kinds)) = engine.variable_mana_constraint(cursor.subject) else {
        return Ok(BTreeMap::new());
    };
    let component =
        CostComponentId(u32::try_from(index).map_err(|_| SimulationError::InvalidAction)?);
    let player = engine
        .player(cursor.decision_player)
        .ok_or(SimulationError::InvalidAction)?;
    let permissions = engine.mana_spend_permissions(cursor.decision_player);
    Ok(player
        .mana
        .iter()
        .filter_map(|unit| {
            Some((
                (component, unit.kind),
                permissions.unique_substitute(unit.kind, kinds)?,
            ))
        })
        .collect())
}
