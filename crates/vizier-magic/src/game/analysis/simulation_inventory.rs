//! Public decklist priors close the admitted definition set. Actual hidden
//! cards are never consulted; every result remains conditional on this prior.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::CardDefId;
use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use crate::{AnalysisIdentity, CardPack, MagicEngine};

use super::{
    MAX_COMBAT_ANALYSIS_CARDS, SimulationDecklist, SimulationError, SimulationObservation,
    SimulationProfileId,
};

pub(super) fn canonicalize(
    decks: &[SimulationDecklist],
) -> Result<Vec<SimulationDecklist>, SimulationError> {
    if decks.len() != 2
        || decks
            .iter()
            .any(|deck| deck.player.0 == 0 || deck.definitions.len() > MAX_COMBAT_ANALYSIS_CARDS)
        || decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
            > MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(SimulationError::InvalidObservation);
    }
    let mut canonical = decks.to_vec();
    canonical.sort_by_key(|deck| deck.player);
    if canonical[0].player == canonical[1].player {
        return Err(SimulationError::InvalidObservation);
    }
    for deck in &mut canonical {
        deck.definitions.sort();
    }
    Ok(canonical)
}

pub(super) fn validate(
    pack: &CardPack,
    observation: &SimulationObservation,
) -> Result<(), SimulationError> {
    if canonicalize(&observation.declared_decks)? != observation.declared_decks {
        return Err(SimulationError::InvalidObservation);
    }
    let players = observation
        .players
        .iter()
        .map(|p| p.id)
        .collect::<BTreeSet<_>>();
    if observation
        .declared_decks
        .iter()
        .map(|deck| deck.player)
        .collect::<BTreeSet<_>>()
        != players
    {
        return Err(SimulationError::InvalidObservation);
    }
    let definitions = observation
        .declared_decks
        .iter()
        .flat_map(|deck| &deck.definitions)
        .copied()
        .collect();
    validate_profile(pack, observation.profile, &definitions)?;
    validate_conservation(observation)
}

pub(super) fn validate_profile(
    pack: &CardPack,
    profile: SimulationProfileId,
    definitions: &BTreeSet<CardDefId>,
) -> Result<(), SimulationError> {
    match profile {
        SimulationProfileId::DeclaredPrintedCombatV1 => {
            super::profile::validate_declared(pack, definitions)
        }
        SimulationProfileId::DeclaredTapDamageV1 => {
            super::profile::validate_declared_damage(pack, definitions)
        }
        SimulationProfileId::DeclaredTargetedSpellsV1 => {
            super::profile::validate_declared_targeted(pack, definitions)
        }
        _ => return Err(SimulationError::UnsupportedProfile),
    }
    .map_err(|_| SimulationError::UnsupportedProfile)
}

pub(super) fn validate_unit_mana(
    pack: &CardPack,
    definitions: &BTreeSet<CardDefId>,
) -> Result<(), SimulationError> {
    if definitions
        .iter()
        .any(|id| pack.is_land(*id) && !super::profile::unit_mana_only(pack, *id))
    {
        return Err(SimulationError::UnsupportedProfile);
    }
    Ok(())
}

fn validate_conservation(observation: &SimulationObservation) -> Result<(), SimulationError> {
    let mut remaining: BTreeMap<(PlayerId, CardDefId), usize> = BTreeMap::new();
    for deck in &observation.declared_decks {
        for definition in &deck.definitions {
            *remaining.entry((deck.player, *definition)).or_default() += 1;
        }
    }
    let known = observation
        .battlefield
        .iter()
        .map(|card| {
            let AnalysisIdentity::Card(definition) = card.facts.identity else {
                return Err(SimulationError::IncompleteKnowledge);
            };
            Ok((card.facts.owner, definition))
        })
        .chain(
            observation
                .zones
                .iter()
                .flat_map(|zone| &zone.known)
                .map(|card| Ok((card.owner, card.definition))),
        );
    for identity in known {
        let count = remaining
            .get_mut(&identity?)
            .ok_or(SimulationError::InvalidObservation)?;
        *count = count
            .checked_sub(1)
            .ok_or(SimulationError::InvalidObservation)?;
    }
    for deck in &observation.declared_decks {
        let unknown = observation
            .zones
            .iter()
            .filter(|zone| zone.owner == Some(deck.player))
            .map(|zone| (zone.count as usize).saturating_sub(zone.known.len()))
            .sum::<usize>();
        let stock = remaining
            .iter()
            .filter(|((owner, _), _)| *owner == deck.player)
            .map(|(_, count)| *count)
            .sum::<usize>();
        if unknown != stock {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

impl SimulationObservation {
    /// Commitment to this admitted observation's canonical, public prior. It is
    /// independent of actual hidden cards, allocation IDs, RNG and history.
    #[must_use]
    pub fn declared_prior_commitment(&self) -> Option<Hash256> {
        if !self.profile.is_declared() {
            return None;
        }
        let mut hash = CanonicalHasher::new(
            if self.profile == SimulationProfileId::DeclaredTargetedSpellsV1 {
                b"vizier-simulation-targeted-inventory-v1"
            } else if self.profile == SimulationProfileId::DeclaredTapDamageV1 {
                b"vizier-simulation-damage-inventory-v1"
            } else {
                b"vizier-simulation-public-inventory-v1"
            },
        );
        hash.hash(self.cardpack_hash);
        for deck in &self.declared_decks {
            hash.u32(deck.player.0);
            hash.u64(u64::try_from(deck.definitions.len()).ok()?);
            for definition in &deck.definitions {
                hash.u32(definition.index());
            }
        }
        Some(hash.finish())
    }
}

impl MagicEngine {
    /// Exports permitted facts with caller-authorized public decklists. These
    /// are explicit assumptions, never recovered from live hidden card zones.
    ///
    /// # Errors
    /// Rejects invalid viewers, malformed public priors and unsupported timing.
    pub fn observe_for_simulation_with_decks(
        &self,
        viewer: PlayerId,
        decks: &[SimulationDecklist],
    ) -> Result<SimulationObservation, SimulationError> {
        self.simulation_export_with_decks(viewer, decks)
            .map(|export| export.observation)
    }

    /// Exports permitted facts under an explicitly selected declared profile.
    ///
    /// # Errors
    /// Rejects unsupported profile selection, viewers or malformed public priors.
    pub fn observe_for_simulation_with_profile(
        &self,
        viewer: PlayerId,
        decks: &[SimulationDecklist],
        profile: SimulationProfileId,
    ) -> Result<SimulationObservation, SimulationError> {
        self.simulation_export_with_profile(viewer, decks, profile)
            .map(|export| export.observation)
    }

    pub(in crate::game) fn simulation_export_with_profile(
        &self,
        viewer: PlayerId,
        decks: &[SimulationDecklist],
        profile: SimulationProfileId,
    ) -> Result<crate::game::projection::simulation::SimulationExport, SimulationError> {
        if !profile.is_declared() {
            return Err(SimulationError::UnsupportedProfile);
        }
        let declared = canonicalize(decks)?;
        let mut exported = self.simulation_export_profile(viewer, profile)?;
        if exported.observation.profile == SimulationProfileId::PrintedCombatV1 {
            exported.observation.profile = profile;
        }
        exported.observation.declared_decks = declared;
        Ok(exported)
    }

    pub(in crate::game) fn simulation_export_with_decks(
        &self,
        viewer: PlayerId,
        decks: &[SimulationDecklist],
    ) -> Result<crate::game::projection::simulation::SimulationExport, SimulationError> {
        self.simulation_export_with_profile(
            viewer,
            decks,
            SimulationProfileId::DeclaredPrintedCombatV1,
        )
    }
}
