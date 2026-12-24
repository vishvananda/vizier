//! Quote one fixed mana alternative of a suspended resolution on a recipient root.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{PaymentOutcomeScope, PaymentPlanningLimits, SemanticSearchRequest, SimulationError};
use crate::{
    CardPack, MagicView, SemanticObjectReferences, SemanticPendingSubject, SemanticReferenceGraph,
};
use vizier_content_magic::{AbilityOwner, CounterPaymentSpec};
use vizier_rules::{ActionKind, Operation};

use crate::game::{in_flight::InFlightStage, mana, mana_floating, payment_requirement};

/// A public candidate that may use the ordered resolution mana alternative quote.
/// The quote reconstructs the pending decision and checks the production cost.
#[must_use]
pub fn supports_ordered_resolution_mana_payment(
    pack: &CardPack,
    graph: &SemanticReferenceGraph,
) -> bool {
    let catalog = pack.catalog();
    let has_alternatives = |id| {
        catalog
            .ability(id)
            .and_then(|ability| ability.programs.resolution)
            .and_then(|program| catalog.program(program))
            .is_some_and(|program| {
                program.operations.iter().any(|operation| {
                    let Operation::ApplyAction { kind, inputs, .. } = operation else {
                        return false;
                    };
                    if *kind == ActionKind::DamageEachPlayerUnlessPlayerPays {
                        return true;
                    }
                    *kind == ActionKind::CounterTargetUnlessControllerPays
                        && inputs.get(1).is_some_and(|cost| {
                            program.operations.iter().any(|operation| {
                                matches!(operation, Operation::ConstInt { out, value }
                                    if out == cost && CounterPaymentSpec::decode_mana_alternatives(*value).is_some())
                            })
                        })
                })
            })
    };
    let Some(pending) = &graph.pending_payment else {
        return false;
    };
    let ability = |references: &SemanticObjectReferences| {
        references
            .activated
            .as_ref()
            .map(|ability| ability.definition)
            .or_else(|| {
                references
                    .triggered
                    .as_ref()
                    .map(|ability| ability.definition)
            })
    };
    match pending.subject {
        SemanticPendingSubject::ResolutionAbility(handle) => graph
            .stack
            .iter()
            .find(|row| row.object == handle)
            .and_then(|row| ability(&row.references))
            .is_some_and(has_alternatives),
        SemanticPendingSubject::RetainedResolutionAbility(handle) => graph
            .ability_snapshots
            .iter()
            .find(|row| row.handle == handle)
            .and_then(|row| ability(&row.references))
            .is_some_and(has_alternatives),
        SemanticPendingSubject::ResolutionSpell(handle) => graph
            .stack
            .iter()
            .find(|row| row.object == handle)
            .and_then(|row| row.spell.as_ref())
            .and_then(|spell| spell.representation.known())
            .and_then(|card| catalog.intrinsic_abilities(AbilityOwner::Face(card.face.face)))
            .is_some_and(|abilities| abilities.iter().copied().any(has_alternatives)),
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::CombatDeclaration
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary => false,
    }
}

pub struct RecipientOrderedManaPayment {
    pub has_next: bool,
    pub floating: Option<Vec<u32>>,
}

/// Quote the current printed alternative against floating mana alone, before
/// committing a decision. When supplied, `selected` is the exact spend.
///
/// # Errors
/// Rejects an unsupported root, stale alternative or malformed selection.
pub fn quote_ordered_resolution_mana_payment(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    view: &MagicView,
    alternative: usize,
    selected: Option<&[u32]>,
    limits: PaymentPlanningLimits,
) -> Result<RecipientOrderedManaPayment, SimulationError> {
    if !request.prefix.is_empty()
        || request.graph.viewer != view.viewer
        || view
            .payment
            .as_ref()
            .is_none_or(|payment| payment.authority != view.viewer)
        || !supports_ordered_resolution_mana_payment(pack, request.graph)
    {
        return Err(SimulationError::InvalidAction);
    }
    let limits = PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..limits
    };
    let (root, _) = super::recipient_payment::materialize_position(pack, request, limits)?;
    super::recipient_payment::validate_cost_queries(&root, PaymentOutcomeScope::CostBoundary)?;
    let mut engine = root.engine().clone();
    let cursor = engine
        .in_flight
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return Err(SimulationError::InvalidAction);
    };
    if !engine.has_mana_only_resolution_payment()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
    {
        return Err(SimulationError::InvalidAction);
    }
    let alternatives =
        payment_requirement::alternatives_for_subject(&engine, cursor.subject, choices)
            .filter(|costs| costs.len() > 1)
            .ok_or(SimulationError::InvalidAction)?;
    let cost = alternatives
        .get(alternative)
        .ok_or(SimulationError::InvalidAction)?;
    let floating = if let Some(selected) = selected {
        let payer = cursor.decision_player;
        let pool = &engine
            .player(payer)
            .ok_or(SimulationError::InvalidAction)?
            .mana;
        let selection =
            mana_floating::split(pool, selected).ok_or(SimulationError::InvalidAction)?;
        let spend_kind = engine.mana_spend_kind_for_subject(cursor.subject);
        let permissions = engine.mana_spend_permissions_for_subject(payer, cursor.subject);
        let unlimited = engine.unlimited_mana_for(payer);
        mana::spend_mana(
            &selection.chosen,
            cost,
            &spend_kind,
            &permissions,
            unlimited,
        )
        .is_some_and(|payment| payment.remaining.is_empty())
        .then(|| selected.to_vec())
    } else {
        engine
            .choose_floating_for_auto_pay_cost(&[], cost)
            .and_then(|()| {
                engine
                    .in_flight
                    .as_ref()
                    .map(|cursor| cursor.spent_floating.clone())
            })
    };
    Ok(RecipientOrderedManaPayment {
        has_next: alternative + 1 < alternatives.len(),
        floating,
    })
}
