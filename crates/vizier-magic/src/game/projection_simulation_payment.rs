//! Recipient-owned payment facts. Never inspect an opponent's private cursor
//! to decide admission; the ordinary projection must first expose this choice.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use vizier_core::ObjectId;

use crate::game::in_flight::{InFlightStage, InFlightSubject};

use crate::{
    AnalysisHandle, MagicEngine, MagicView, SimulationError, SimulationManaActivation,
    SimulationPayment,
};

impl MagicEngine {
    pub(super) fn simulation_known_mana_order(
        &self,
        viewer: vizier_core::PlayerId,
    ) -> Result<Vec<crate::state::ManaKind>, SimulationError> {
        let staged = self
            .in_flight
            .as_ref()
            .filter(|pending| pending.meta.player == viewer)
            .and_then(|_| self.in_flight_mana());
        let units = staged.as_deref().unwrap_or(
            &self
                .player(viewer)
                .ok_or(SimulationError::InvalidObservation)?
                .mana,
        );
        let mut order = Vec::new();
        for unit in units {
            let count = usize::try_from(unit.amount.get())
                .map_err(|_| SimulationError::InvalidObservation)?;
            if count > crate::MAX_SIMULATION_MANA_UNITS - order.len() {
                return Err(SimulationError::InvalidObservation);
            }
            order.extend(std::iter::repeat_n(unit.kind, count));
        }
        Ok(order)
    }

    pub(super) fn simulation_cast_source(&self, view: &MagicView) -> Option<ObjectId> {
        if view.payment.is_none() && view.decision.is_none() {
            return None;
        }
        match self.in_flight.as_ref()?.subject {
            InFlightSubject::Cast(source) | InFlightSubject::CastBack(source) => Some(source),
            InFlightSubject::PlayLand(_)
            | InFlightSubject::ActivatedAbility(_)
            | InFlightSubject::ResolutionAbility(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => None,
        }
    }

    // Selected mana sources are known only to the payment recipient. Include
    // that permitted relation when canonicalizing otherwise identical cards.
    pub(super) fn simulation_selected_mana(&self, view: &MagicView) -> BTreeMap<ObjectId, usize> {
        if view.payment.is_none() {
            return BTreeMap::new();
        }
        self.in_flight
            .as_ref()
            .into_iter()
            .flat_map(|pending| {
                pending
                    .activated_mana_abilities
                    .iter()
                    .enumerate()
                    .map(|(ordinal, activation)| (activation.source, ordinal))
            })
            .collect()
    }

    pub(super) fn simulation_payment(
        &self,
        view: &MagicView,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<Option<SimulationPayment>, SimulationError> {
        let Some(visible) = &view.payment else {
            return Ok(None);
        };
        let pending = self
            .in_flight
            .as_ref()
            .ok_or(SimulationError::InvalidObservation)?;
        let InFlightStage::Payment(choices) = &pending.stage else {
            return Err(SimulationError::UnsupportedTiming);
        };
        let (InFlightSubject::Cast(source) | InFlightSubject::CastBack(source)) = pending.subject
        else {
            return Err(SimulationError::UnsupportedTiming);
        };
        if pending.decision_player != visible.authority
            || visible.subject != visible.authority
            || !pending.activated_special_mana.is_empty()
        {
            return Err(SimulationError::UnsupportedTiming);
        }
        let handle = |object| {
            bindings
                .iter()
                .find_map(|(handle, bound)| (*bound == object).then_some(*handle))
                .ok_or(SimulationError::IncompleteKnowledge)
        };
        let selected = pending
            .activated_mana_abilities
            .iter()
            .map(|activation| {
                Ok(SimulationManaActivation {
                    source: handle(activation.source)?,
                    ordinal: activation.ability_ordinal,
                    mana: activation.mana_kind,
                    sacrifice: activation.sacrifice.map(handle).transpose()?,
                    counters_removed: activation.counters_removed,
                })
            })
            .collect::<Result<Vec<_>, SimulationError>>()?;
        let floating = floating_positions(
            &self
                .player(visible.subject)
                .ok_or(SimulationError::InvalidObservation)?
                .mana,
            &pending.spent_floating,
        )?;
        Ok(Some(SimulationPayment {
            player: visible.subject,
            announcement: crate::SimulationAnnouncement::Spell {
                card: handle(source)?,
            },
            targets: super::simulation_ability::simulation_announced_targets(
                choices,
                bindings,
                &BTreeMap::new(),
            )?,
            selected,
            floating,
        }))
    }
}

/// Where each chosen floating mana sits in the pool counted one mana at a
/// time: the unit's first mana, then the next of that unit for each further
/// choice of it.
fn floating_positions(
    pool: &[crate::state::ManaUnit],
    spent: &[u32],
) -> Result<Vec<u32>, SimulationError> {
    let mut starts = Vec::with_capacity(pool.len());
    let mut next = 0_u32;
    for unit in pool {
        starts.push(next);
        let amount =
            u32::try_from(unit.amount.get()).map_err(|_| SimulationError::InvalidObservation)?;
        next = next
            .checked_add(amount)
            .ok_or(SimulationError::InvalidObservation)?;
    }
    let mut taken = vec![0_u32; pool.len()];
    spent
        .iter()
        .map(|unit| {
            let index = usize::try_from(*unit).map_err(|_| SimulationError::InvalidObservation)?;
            let start = *starts
                .get(index)
                .ok_or(SimulationError::InvalidObservation)?;
            let position = start + taken[index];
            taken[index] += 1;
            Ok(position)
        })
        .collect()
}
