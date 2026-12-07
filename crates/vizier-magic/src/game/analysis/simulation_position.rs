use std::collections::{BTreeMap, BTreeSet};

use crate::state::ZoneKind;
use crate::{
    AnalysisCardSlot, AnalysisIdentity, AnalysisPermanent, AnalysisPlayer, AnalysisZone, CardPack,
    CombatAnalysisObservation,
};

use super::{
    MAX_COMBAT_ANALYSIS_CARDS, ObservedCombatPosition, SimulationError, SimulationHypothesis,
    SimulationKnowledgeAdmission, SimulationObservation,
};

#[derive(Clone)]
pub struct ObservedSimulationPosition {
    pub(super) pack: CardPack,
    pub(super) observation: SimulationObservation,
}

impl ObservedSimulationPosition {
    /// Imports a semantically complete root for the declared execution profile.
    ///
    /// # Errors
    /// Rejects unsupported timing/knowledge and inconsistent public facts.
    pub fn import(
        pack: CardPack,
        observation: SimulationObservation,
    ) -> Result<Self, SimulationError> {
        validate(&pack, &observation)?;
        Ok(Self { pack, observation })
    }

    #[must_use]
    pub const fn observation(&self) -> &SimulationObservation {
        &self.observation
    }

    /// Validates complete assumed cards against public knowledge and the caller's
    /// declared decklist prior. No authoritative hidden cards are consulted.
    ///
    /// # Errors
    /// Rejects missing/duplicate cards, wrong owners/order and mismatched priors.
    pub fn validate_hypothesis(
        &self,
        hypothesis: &SimulationHypothesis,
    ) -> Result<(), SimulationError> {
        self.observation.validate_mana_hypothesis(hypothesis)?;
        super::simulation_past_root::validate_hypothesis(&self.observation, hypothesis)?;
        if self.observation.profile.is_declared()
            && super::simulation_inventory::canonicalize(&hypothesis.declared_decks)?
                != self.observation.declared_decks
        {
            return Err(SimulationError::InvalidHypothesis);
        }
        if hypothesis.id == 0
            || hypothesis.declared_decks.len() != 2
            || hypothesis.zones.len() != self.observation.zones.len()
        {
            return Err(SimulationError::InvalidHypothesis);
        }
        let mut required = BTreeMap::new();
        let mut players = BTreeSet::new();
        for deck in &hypothesis.declared_decks {
            if !players.insert(deck.player)
                || !self.observation.players.iter().any(|p| p.id == deck.player)
                || deck.definitions.len() > MAX_COMBAT_ANALYSIS_CARDS
            {
                return Err(SimulationError::InvalidHypothesis);
            }
            for definition in &deck.definitions {
                *required
                    .entry((deck.player, *definition))
                    .or_insert(0_usize) += 1;
            }
        }
        let mut actual = BTreeMap::new();
        for card in &self.observation.battlefield {
            let AnalysisIdentity::Card(definition) = card.facts.identity else {
                return Err(SimulationError::IncompleteKnowledge);
            };
            *actual
                .entry((card.facts.owner, definition))
                .or_insert(0_usize) += 1;
        }
        let mut zones = BTreeSet::new();
        for zone in &hypothesis.zones {
            if !zones.insert((zone.kind, zone.owner)) {
                return Err(SimulationError::InvalidHypothesis);
            }
            let known = self
                .observation
                .zones
                .iter()
                .find(|known| known.kind == zone.kind && known.owner == zone.owner)
                .ok_or(SimulationError::InvalidHypothesis)?;
            validate_zone_hypothesis(known, zone)?;
            for card in &zone.cards {
                if self.pack.get(card.definition).is_none() {
                    return Err(SimulationError::ContentMismatch);
                }
                *actual
                    .entry((card.owner, card.definition))
                    .or_insert(0_usize) += 1;
            }
        }
        if actual != required {
            return Err(SimulationError::InvalidHypothesis);
        }
        Ok(())
    }
}

fn validate(pack: &CardPack, observation: &SimulationObservation) -> Result<(), SimulationError> {
    if observation.profile == super::SimulationProfileId::Unsupported
        || (observation.profile == super::SimulationProfileId::PrintedCombatV1
            && !observation.declared_decks.is_empty())
    {
        return Err(SimulationError::UnsupportedProfile);
    }
    if observation.players.len() != 2
        || observation.stack.len() > super::MAX_SIMULATION_STACK_ENTRIES
        || observation
            .past_permanents
            .len()
            .saturating_add(observation.past_spells.len())
            > super::MAX_SIMULATION_PAST_OBJECTS
        || observation
            .stack
            .iter()
            .any(|entry| entry.kind.targets().len() > super::MAX_SIMULATION_TARGETS)
        || observation
            .past_spells
            .iter()
            .any(|entry| entry.targets.len() > super::MAX_SIMULATION_TARGETS)
        || observation.battlefield.len() > super::MAX_COMBAT_ANALYSIS_PERMANENTS
        || observation.zones.len() > super::MAX_COMBAT_ANALYSIS_ZONES
        || observation.zones.iter().any(|zone| {
            zone.count as usize > MAX_COMBAT_ANALYSIS_CARDS
                || zone.known.len() > zone.count as usize
        })
    {
        return Err(SimulationError::InvalidObservation);
    }
    let query_observation = CombatAnalysisObservation {
        profile: crate::CombatAnalysisProfileId::PrintedCombatV1,
        cardpack_hash: observation.cardpack_hash,
        viewer: observation.viewer,
        players: observation
            .players
            .iter()
            .map(|p| AnalysisPlayer {
                id: p.id,
                life: p.life,
            })
            .collect(),
        battlefield: observation
            .battlefield
            .iter()
            .map(|p| AnalysisPermanent {
                handle: p.handle,
                facts: p.facts.clone(),
            })
            .collect(),
        zones: observation
            .zones
            .iter()
            .map(|zone| {
                let mut cards = zone
                    .known
                    .iter()
                    .cloned()
                    .map(AnalysisCardSlot::Known)
                    .collect::<Vec<_>>();
                if zone.count as usize <= MAX_COMBAT_ANALYSIS_CARDS {
                    cards.resize(zone.count as usize, AnalysisCardSlot::Unknown);
                }
                AnalysisZone {
                    kind: zone.kind,
                    owner: zone.owner,
                    cards,
                }
            })
            .collect(),
    };
    if observation.profile.is_declared() {
        super::position::validate_observation(pack, &query_observation)
            .map_err(|_| SimulationError::InvalidObservation)?;
        super::simulation_inventory::validate(pack, observation)?;
    } else {
        ObservedCombatPosition::import(pack.clone(), query_observation)
            .map_err(|_| SimulationError::UnsupportedProfile)?;
    }
    let definitions = if observation.profile.is_declared() {
        observation
            .declared_decks
            .iter()
            .flat_map(|deck| deck.definitions.iter().copied())
            .collect::<BTreeSet<_>>()
    } else {
        pack.catalog().cards.iter().map(|card| card.id).collect()
    };
    super::simulation_inventory::validate_unit_mana(pack, &definitions)?;
    super::simulation_past_root::validate(pack, observation)?;
    observation.validate_mana_knowledge()?;
    super::simulation_opening_root::validate(observation)?;
    super::simulation_memory::validate(observation)?;
    super::simulation_stack_root::validate(pack, observation)?;
    super::simulation_payment_root::validate(pack, observation)?;
    super::simulation_activation_root::validate(pack, observation)?;
    super::simulation_cleanup_root::validate(observation)?;
    super::simulation_combat_root::validate(observation)?;
    if observation.players.iter().any(|player| {
        player.life <= 0
            || !(0..=1).contains(&player.lands_played)
            || player.cards_drawn < 0
            || player.spells_cast < 0
            || !(0..=1).contains(&player.attacks_declared)
    }) {
        return Err(SimulationError::UnsupportedTiming);
    }
    if observation.knowledge != SimulationKnowledgeAdmission::Complete {
        return Err(SimulationError::IncompleteKnowledge);
    }
    for card in &observation.battlefield {
        if card.facts.owner != card.facts.controller
            || card.facts.face_down
            || card.facts.phased_out
            || !card.facts.counters.is_empty()
            || (!observation.profile.supports_abilities()
                && card.facts.damage != 0
                && !matches!(
                    observation.timing.phase,
                    crate::state::PhaseKind::PostcombatMain | crate::state::PhaseKind::Ending
                )
                && !observation
                    .combat
                    .as_ref()
                    .is_some_and(super::simulation_damage_root::completed))
            || !matches!(card.facts.identity, AnalysisIdentity::Card(_))
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
    }
    validate_zones(observation)
}

fn validate_zones(observation: &SimulationObservation) -> Result<(), SimulationError> {
    let mut expected = BTreeSet::from([(ZoneKind::Exile, None), (ZoneKind::Stack, None)]);
    for player in &observation.players {
        for kind in [ZoneKind::Hand, ZoneKind::Library, ZoneKind::Graveyard] {
            expected.insert((kind, Some(player.id)));
        }
    }
    if observation.ante {
        expected.insert((ZoneKind::Ante, None));
    }
    let mut found = BTreeSet::new();
    let mut total = observation.battlefield.len();
    for zone in &observation.zones {
        total = total.saturating_add(zone.count as usize);
        if !found.insert((zone.kind, zone.owner))
            || zone.known.len() > zone.count as usize
            || total > MAX_COMBAT_ANALYSIS_CARDS
        {
            return Err(SimulationError::InvalidObservation);
        }
        let allowed = if matches!(zone.kind, ZoneKind::Hand | ZoneKind::Library) {
            zone.owner.into_iter().collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if zone.allowed_unknown_owners != allowed
            || (allowed.is_empty() && zone.known.len() != zone.count as usize)
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let mut positions = BTreeSet::new();
        let mut handles = BTreeSet::new();
        for position in &zone.positions {
            if position.index >= zone.count
                || !positions.insert(position.index)
                || !handles.insert(position.card)
                || !zone.known.iter().any(|card| card.handle == position.card)
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
        if zone
            .known
            .iter()
            .any(|card| zone.owner.is_some_and(|owner| owner != card.owner))
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    if found != expected {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

fn validate_zone_hypothesis(
    known: &super::SimulationZoneKnowledge,
    zone: &super::HypothesisZone,
) -> Result<(), SimulationError> {
    if zone.cards.len() != known.count as usize {
        return Err(SimulationError::InvalidHypothesis);
    }
    let mut used = BTreeSet::new();
    for (index, card) in zone.cards.iter().enumerate() {
        if let Some(handle) = card.known_handle {
            if !used.insert(handle) {
                return Err(SimulationError::InvalidHypothesis);
            }
            let expected = known
                .known
                .iter()
                .find(|card| card.handle == handle)
                .ok_or(SimulationError::InvalidHypothesis)?;
            if expected.definition != card.definition
                || expected.owner != card.owner
                || known
                    .positions
                    .iter()
                    .any(|position| position.card == handle && position.index as usize != index)
            {
                return Err(SimulationError::InvalidHypothesis);
            }
        } else if !known.allowed_unknown_owners.contains(&card.owner) {
            return Err(SimulationError::InvalidHypothesis);
        }
    }
    if used.len() != known.known.len() {
        return Err(SimulationError::InvalidHypothesis);
    }
    Ok(())
}
