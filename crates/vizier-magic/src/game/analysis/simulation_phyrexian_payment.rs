//! Bind the shared owner's complete life payments to recipient-local handles.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    SemanticEffectHandle, SimulationError, SimulationManaActivation, SimulationPaymentSelection,
};
use crate::state::EffectId;
use crate::{AnalysisHandle, MagicEngine};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn selection(
    engine: &MagicEngine,
    viewer: PlayerId,
    handles: &BTreeMap<ObjectId, AnalysisHandle>,
    effects: &BTreeMap<SemanticEffectHandle, EffectId>,
) -> Result<Vec<SimulationPaymentSelection>, SimulationError> {
    let mut payments = engine
        .phyrexian_payment_selections(viewer)
        .unwrap_or_default()
        .into_iter()
        .map(|p| (None, p))
        .collect::<Vec<_>>();
    payments.extend(
        crate::game::payment::assist::contributions(engine)
            .into_iter()
            .map(|c| (Some(c.amount), c.payment)),
    );
    payments
        .into_iter()
        .map(|(amount, payment)| {
            Ok(SimulationPaymentSelection {
                floating_assignments: Vec::new(),
                assist_player: None,
                assist_amount: amount,
                phyrexian_life: payment.phyrexian_life,
                triggered_mana: super::simulation_triggered_mana::project_payment(
                    &payment.triggered_mana,
                    |object| {
                        handles
                            .get(&object)
                            .copied()
                            .ok_or(SimulationError::InvalidObservation)
                    },
                )?,
                sources: payment
                    .sources
                    .into_iter()
                    .map(|source| {
                        Ok(SimulationManaActivation {
                            source: *handles
                                .get(&source.source)
                                .ok_or(SimulationError::InvalidObservation)?,
                            ordinal: source.ability_ordinal,
                            mana: source.mana_kind,
                            sacrifice: None,
                            counters_removed: source.counters_removed,
                        })
                    })
                    .collect::<Result<_, SimulationError>>()?,
                special_sources: payment
                    .special_sources
                    .into_iter()
                    .map(|effect| {
                        effects
                            .iter()
                            .find_map(|(handle, value)| (*value == effect).then_some(*handle))
                            .ok_or(SimulationError::InvalidObservation)
                    })
                    .collect::<Result<_, _>>()?,
                floating: payment.floating,
                sacrifices: payment
                    .sacrifices
                    .into_iter()
                    .map(|object| {
                        handles
                            .get(&object)
                            .copied()
                            .ok_or(SimulationError::InvalidObservation)
                    })
                    .collect::<Result<_, _>>()?,
                counters: payment
                    .counters
                    .into_iter()
                    .map(|pick| {
                        Ok(super::SemanticCounterOffer {
                            object: handles
                                .get(&pick.object)
                                .copied()
                                .ok_or(SimulationError::InvalidObservation)?,
                            kind: pick.kind,
                        })
                    })
                    .collect::<Result<_, SimulationError>>()?,
            })
        })
        .collect()
}
