//! Native diagnostics over an explicit public inventory and immutable cardpack.

use std::collections::BTreeSet;

use vizier_content_magic::CardDefId;

use crate::CardPack;

use super::{SimulationDecklist, SimulationError, SimulationProfileId, simulation_inventory};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationAdmissionReport {
    /// The entire declared definition set passes the production profile and
    /// one-unit basic-mana gates. This does not certify a runtime observation,
    /// format legality, successful search, or a completed duel.
    pub admitted: bool,
    /// The selected declared profile and inventory-independent rules contract
    /// are supported. False leaves card diagnostics empty rather than blaming
    /// every definition for a global incompatibility.
    pub profile_supported: bool,
    /// Sorted unique definitions whose singleton production gates fail.
    /// These are diagnostics only: an empty list never replaces `admitted`.
    pub unsupported_definitions: Vec<CardDefId>,
}

impl SimulationProfileId {
    /// Audits two caller-declared inventories without inspecting a live engine.
    /// Canonicalization preserves every copy and enforces the existing total
    /// card bound before the definition support set is formed. Only the full
    /// set's production gates determine `admitted`; singleton probes identify
    /// individual blockers without certifying combined support.
    ///
    /// # Errors
    /// Rejects malformed or oversized two-player inventories and definitions
    /// absent from the supplied pack with `InvalidObservation`.
    pub fn audit_decks(
        &self,
        pack: &CardPack,
        decks: &[SimulationDecklist],
    ) -> Result<SimulationAdmissionReport, SimulationError> {
        let canonical = simulation_inventory::canonicalize(decks)?;
        let definitions = canonical
            .iter()
            .flat_map(|deck| deck.definitions.iter().copied())
            .collect::<BTreeSet<_>>();
        if definitions.iter().any(|id| pack.get(*id).is_none()) {
            return Err(SimulationError::InvalidObservation);
        }
        let profile_supported =
            simulation_inventory::validate_profile(pack, *self, &BTreeSet::new()).is_ok();
        let admitted = profile_supported && definition_gate(pack, *self, &definitions).is_ok();
        let unsupported_definitions = if profile_supported && !admitted {
            definitions
                .into_iter()
                .filter(|id| definition_gate(pack, *self, &BTreeSet::from([*id])).is_err())
                .collect()
        } else {
            Vec::new()
        };
        Ok(SimulationAdmissionReport {
            admitted,
            profile_supported,
            unsupported_definitions,
        })
    }
}

fn definition_gate(
    pack: &CardPack,
    profile: SimulationProfileId,
    definitions: &BTreeSet<CardDefId>,
) -> Result<(), SimulationError> {
    simulation_inventory::validate_profile(pack, profile, definitions)?;
    simulation_inventory::validate_unit_mana(pack, definitions)
}

#[cfg(test)]
#[path = "simulation_admission_tests.rs"]
mod tests;
