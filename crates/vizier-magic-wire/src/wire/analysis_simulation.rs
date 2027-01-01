#![forbid(clippy::wildcard_enum_match_arm)]
//! Bounded V8 facts for independent hypothetical production execution.

use prost::Message;
use vizier_core::{DenseId, Hash256, PlayerId};
use vizier_magic::{
    AnalysisHandle, AnalysisKnownCard, AnalysisPermanent, MAX_COMBAT_ANALYSIS_CARDS,
    MAX_COMBAT_ANALYSIS_PERMANENTS, MAX_COMBAT_ANALYSIS_ZONES, MAX_SIMULATION_MANA_UNITS,
    MAX_SIMULATION_PAST_OBJECTS, MAX_SIMULATION_STACK_ENTRIES, MAX_SIMULATION_TARGET_CANDIDATES,
    SimulationAttacker, SimulationBlockStatus, SimulationCleanupDiscard, SimulationCombat,
    SimulationKnowledgeAdmission, SimulationKnownPosition, SimulationManaActivation,
    SimulationMemoryBasis, SimulationObservation, SimulationPayment, SimulationPermanent,
    SimulationPlayer, SimulationTiming, SimulationZoneKnowledge,
};
use vizier_protocol::vizier::analysis::{v1 as facts, v8 as wire};

use super::{WireError, WireErrorKind, analysis_facts, analysis_observation, required};

/// Encodes every V8 observation field without completing unknown cards.
#[must_use]
pub fn encode_simulation_observation(value: &SimulationObservation) -> Vec<u8> {
    wire::SimulationObservation {
        schema_version: SimulationObservation::SCHEMA_VERSION,
        cardpack_hash: value.cardpack_hash.0.to_vec(),
        viewer: value.viewer.0,
        profile: super::analysis_decks::encode_profile(value.profile),
        declared_decks: value
            .declared_decks
            .iter()
            .map(super::analysis_decks::encode)
            .collect(),
        cleanup: value.cleanup.as_ref().map(|choice| wire::CleanupDiscard {
            player: choice.player.0,
            minimum: choice.minimum,
            maximum: choice.maximum,
            candidates: choice.candidates.iter().map(|card| card.0).collect(),
        }),
        opening_bottom: value
            .opening_bottom
            .as_ref()
            .map(super::analysis_opening::encode),
        memory_basis: match value.memory_basis {
            SimulationMemoryBasis::StandardMulliganOnly => {
                wire::SimulationMemoryBasis::StandardMulliganOnly
            }
            SimulationMemoryBasis::Unsupported => wire::SimulationMemoryBasis::Unsupported,
        } as i32,
        players: value.players.iter().map(encode_player).collect(),
        timing: Some(encode_timing(&value.timing)),
        battlefield: value
            .battlefield
            .iter()
            .map(|card| wire::SimulationPermanent {
                card: Some(analysis_observation::encode_permanent(&AnalysisPermanent {
                    handle: card.handle,
                    facts: card.facts.clone(),
                })),
                controlled_since_turn_start: card.controlled_since_turn_start,
            })
            .collect(),
        zones: value.zones.iter().map(encode_zone).collect(),
        combat: value.combat.as_ref().map(encode_combat),
        payment: value.payment.as_ref().map(encode_payment),
        stack: value
            .stack
            .iter()
            .map(super::analysis_abilities::encode_stack)
            .collect(),
        past_permanents: value
            .past_permanents
            .iter()
            .map(super::analysis_abilities::encode_past)
            .collect(),
        past_spells: value
            .past_spells
            .iter()
            .map(super::analysis_abilities::encode_past_spell)
            .collect(),
        target_choice: value
            .target_choice
            .as_ref()
            .map(super::analysis_abilities::encode_choice),
        ante: value.ante,
        knowledge: match value.knowledge {
            SimulationKnowledgeAdmission::Complete => wire::KnowledgeAdmission::Complete,
            SimulationKnowledgeAdmission::UnsupportedPositionTracking => {
                wire::KnowledgeAdmission::UnsupportedPositionTracking
            }
            SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime => {
                wire::KnowledgeAdmission::UnsupportedKnowledgeLifetime
            }
        } as i32,
    }
    .encode_to_vec()
}

/// Decodes bounded V8 facts; semantic profile validation remains in the engine.
///
/// # Errors
/// Rejects oversized, malformed or unsupported contracts and invalid tags.
pub fn decode_simulation_observation(bytes: &[u8]) -> Result<SimulationObservation, WireError> {
    check_size(bytes)?;
    let value = wire::SimulationObservation::decode(bytes)
        .map_err(|_| error(WireErrorKind::MalformedProtobuf))?;
    check_version(value.schema_version)?;
    check_collections(&value)?;
    let profile = super::analysis_decks::decode_profile(value.profile)?;
    let knowledge = match wire::KnowledgeAdmission::try_from(value.knowledge) {
        Ok(wire::KnowledgeAdmission::Complete) => SimulationKnowledgeAdmission::Complete,
        Ok(wire::KnowledgeAdmission::UnsupportedPositionTracking) => {
            SimulationKnowledgeAdmission::UnsupportedPositionTracking
        }
        Ok(wire::KnowledgeAdmission::UnsupportedKnowledgeLifetime) => {
            SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime
        }
        Ok(wire::KnowledgeAdmission::Unspecified) | Err(_) => {
            return Err(error(WireErrorKind::UnsupportedVersion));
        }
    };
    Ok(SimulationObservation {
        profile,
        declared_decks: value
            .declared_decks
            .into_iter()
            .map(super::analysis_decks::decode)
            .collect(),
        cleanup: value.cleanup.map(decode_cleanup).transpose()?,
        opening_bottom: value
            .opening_bottom
            .map(super::analysis_opening::decode)
            .transpose()?,
        memory_basis: match wire::SimulationMemoryBasis::try_from(value.memory_basis) {
            Ok(wire::SimulationMemoryBasis::StandardMulliganOnly) => {
                SimulationMemoryBasis::StandardMulliganOnly
            }
            Ok(wire::SimulationMemoryBasis::Unsupported) => SimulationMemoryBasis::Unsupported,
            Ok(wire::SimulationMemoryBasis::Unspecified) | Err(_) => {
                return Err(error(WireErrorKind::UnsupportedVersion));
            }
        },
        cardpack_hash: Hash256(
            value
                .cardpack_hash
                .try_into()
                .map_err(|_| error(WireErrorKind::InvalidHash))?,
        ),
        viewer: PlayerId(value.viewer),
        players: value
            .players
            .into_iter()
            .map(decode_player)
            .collect::<Result<_, _>>()?,
        timing: decode_timing(required(value.timing, "simulation.timing")?)?,
        battlefield: value
            .battlefield
            .into_iter()
            .map(|card| {
                let facts =
                    analysis_facts::decode_permanent(required(card.card, "simulation.permanent")?)?;
                Ok(SimulationPermanent {
                    handle: facts.handle,
                    facts: facts.facts,
                    controlled_since_turn_start: card.controlled_since_turn_start,
                })
            })
            .collect::<Result<_, WireError>>()?,
        zones: value
            .zones
            .into_iter()
            .map(decode_zone)
            .collect::<Result<_, _>>()?,
        ante: value.ante,
        knowledge,
        combat: value.combat.map(decode_combat).transpose()?,
        payment: value.payment.map(decode_payment).transpose()?,
        stack: value
            .stack
            .into_iter()
            .map(super::analysis_abilities::decode_stack)
            .collect::<Result<_, _>>()?,
        past_permanents: value
            .past_permanents
            .into_iter()
            .map(super::analysis_abilities::decode_past)
            .collect::<Result<_, _>>()?,
        past_spells: value
            .past_spells
            .into_iter()
            .map(super::analysis_abilities::decode_past_spell)
            .collect::<Result<_, _>>()?,
        target_choice: value
            .target_choice
            .map(super::analysis_abilities::decode_choice)
            .transpose()?,
    })
}

fn encode_player(value: &SimulationPlayer) -> wire::SimulationPlayer {
    wire::SimulationPlayer {
        id: value.id.0,
        opening_hand: Some(super::topology::encode_opening_hand(value.opening_hand)),
        life: value.life,
        lands_played: value.lands_played,
        cards_drawn: value.cards_drawn,
        spells_cast: value.spells_cast,
        attacks_declared: value.attacks_declared,
        floating_mana: value.floating_mana.to_vec(),
        known_mana_order: value.known_mana_order.as_deref().map(encode_mana_order),
    }
}

fn decode_player(value: wire::SimulationPlayer) -> Result<SimulationPlayer, WireError> {
    Ok(SimulationPlayer {
        id: PlayerId(value.id),
        opening_hand: super::analysis_opening::decode_hand(value.opening_hand)?,
        known_mana_order: value.known_mana_order.map(decode_mana_order).transpose()?,
        life: value.life,
        lands_played: value.lands_played,
        cards_drawn: value.cards_drawn,
        spells_cast: value.spells_cast,
        attacks_declared: value.attacks_declared,
        floating_mana: value
            .floating_mana
            .try_into()
            .map_err(|_| error(WireErrorKind::CollectionTooLarge))?,
    })
}

pub(super) fn encode_mana_order(value: &[vizier_magic::state::ManaKind]) -> wire::ManaOrder {
    wire::ManaOrder {
        kinds: value.iter().copied().map(super::encode_mana_kind).collect(),
    }
}

pub(super) fn decode_mana_order(
    value: wire::ManaOrder,
) -> Result<Vec<vizier_magic::state::ManaKind>, WireError> {
    if value.kinds.len() > MAX_SIMULATION_MANA_UNITS {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    value
        .kinds
        .into_iter()
        .map(super::decode_mana_kind)
        .collect()
}

fn encode_timing(value: &SimulationTiming) -> wire::SimulationTiming {
    wire::SimulationTiming {
        ordinal: value.ordinal,
        active_player: value.active_player.0,
        phase: super::encode_phase(value.phase),
        step: value.step.map(super::encode_step),
        priority_holder: value.priority_holder.map(|player| player.0),
        passed: value.passed.iter().map(|player| player.0).collect(),
        stack_count: value.stack_count,
        combat_active: value.combat_active,
    }
}

fn decode_timing(value: wire::SimulationTiming) -> Result<SimulationTiming, WireError> {
    Ok(SimulationTiming {
        ordinal: value.ordinal,
        active_player: PlayerId(value.active_player),
        phase: super::decode_phase(value.phase)?,
        step: value.step.map(super::decode_step).transpose()?,
        priority_holder: value.priority_holder.map(PlayerId),
        passed: value.passed.into_iter().map(PlayerId).collect(),
        stack_count: value.stack_count,
        combat_active: value.combat_active,
    })
}

fn encode_zone(value: &SimulationZoneKnowledge) -> wire::ZoneKnowledge {
    wire::ZoneKnowledge {
        kind: super::encode_zone(value.kind),
        owner: value.owner.map(|player| player.0),
        count: value.count,
        known: value
            .known
            .iter()
            .map(|card| facts::KnownCard {
                handle: card.handle.0,
                definition: card.definition.index(),
                owner: card.owner.0,
            })
            .collect(),
        positions: value
            .positions
            .iter()
            .map(|position| wire::KnownPosition {
                index: position.index,
                card: position.card.0,
            })
            .collect(),
        allowed_unknown_owners: value
            .allowed_unknown_owners
            .iter()
            .map(|player| player.0)
            .collect(),
    }
}

fn decode_zone(value: wire::ZoneKnowledge) -> Result<SimulationZoneKnowledge, WireError> {
    Ok(SimulationZoneKnowledge {
        kind: super::decode_zone(value.kind)?,
        owner: value.owner.map(PlayerId),
        count: value.count,
        known: value
            .known
            .into_iter()
            .map(|card| AnalysisKnownCard {
                handle: AnalysisHandle(card.handle),
                definition: DenseId::from_index(card.definition),
                owner: PlayerId(card.owner),
            })
            .collect(),
        positions: value
            .positions
            .into_iter()
            .map(|position| SimulationKnownPosition {
                index: position.index,
                card: AnalysisHandle(position.card),
            })
            .collect(),
        allowed_unknown_owners: value
            .allowed_unknown_owners
            .into_iter()
            .map(PlayerId)
            .collect(),
    })
}

fn check_collections(value: &wire::SimulationObservation) -> Result<(), WireError> {
    if value.players.len() != 2
        || value.declared_decks.len() > 2
        || value
            .declared_decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
            > MAX_COMBAT_ANALYSIS_CARDS
        || value.cleanup.as_ref().is_some_and(|choice| {
            choice.candidates.len() > MAX_COMBAT_ANALYSIS_CARDS
                || choice.maximum as usize > MAX_COMBAT_ANALYSIS_CARDS
        })
        || value
            .players
            .iter()
            .any(|player| player.floating_mana.len() != 6)
        || value
            .players
            .iter()
            .filter_map(|player| player.known_mana_order.as_ref())
            .map(|order| order.kinds.len())
            .sum::<usize>()
            > MAX_SIMULATION_MANA_UNITS
        || value
            .timing
            .as_ref()
            .is_some_and(|timing| timing.passed.len() > 2)
        || value.battlefield.len() > MAX_COMBAT_ANALYSIS_PERMANENTS
        || value.stack.len() > MAX_SIMULATION_STACK_ENTRIES
        || value.past_permanents.len() + value.past_spells.len() > MAX_SIMULATION_PAST_OBJECTS
        || value
            .target_choice
            .as_ref()
            .is_some_and(|choice| choice.candidates.len() > MAX_SIMULATION_TARGET_CANDIDATES)
        || value
            .payment
            .as_ref()
            .is_some_and(|payment| payment.selected.len() > MAX_COMBAT_ANALYSIS_PERMANENTS)
        || value.combat.as_ref().is_some_and(|combat| {
            combat.attackers.len() > MAX_COMBAT_ANALYSIS_PERMANENTS
                || combat.blockers.len() > MAX_COMBAT_ANALYSIS_PERMANENTS
        })
        || value.zones.len() > MAX_COMBAT_ANALYSIS_ZONES
        || value
            .zones
            .iter()
            .map(|zone| u64::from(zone.count))
            .sum::<u64>()
            > MAX_COMBAT_ANALYSIS_CARDS as u64
        || value.zones.iter().any(|zone| {
            zone.known.len() > zone.count as usize
                || zone.positions.len() > zone.known.len()
                || zone.allowed_unknown_owners.len() > 2
        })
        || value
            .battlefield
            .iter()
            .filter_map(|card| card.card.as_ref())
            .chain(
                value
                    .past_permanents
                    .iter()
                    .filter_map(|past| past.facts.as_ref()),
            )
            .map(|card| card.counters.len())
            .sum::<usize>()
            > MAX_COMBAT_ANALYSIS_CARDS
    {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    Ok(())
}

pub(super) fn check_size(bytes: &[u8]) -> Result<(), WireError> {
    if bytes.len() > super::MAXIMUM_ANALYSIS_OBSERVATION_BYTES {
        return Err(error(WireErrorKind::MessageTooLarge));
    }
    Ok(())
}

pub(super) fn check_version(version: u32) -> Result<(), WireError> {
    if version != SimulationObservation::SCHEMA_VERSION {
        return Err(error(WireErrorKind::UnsupportedVersion));
    }
    Ok(())
}

fn error(kind: WireErrorKind) -> WireError {
    WireError::new(kind, "simulation.observation")
}

fn encode_combat(value: &SimulationCombat) -> wire::SimulationCombat {
    wire::SimulationCombat {
        damage_pending: value.damage_pending,
        assigned_damage: value
            .assigned_damage
            .iter()
            .map(super::analysis_action::encode_damage)
            .collect(),
        stage: super::topology::encode_combat_stage(value.stage),
        attackers: value
            .attackers
            .iter()
            .map(|card| wire::SimulationAttacker {
                attacker: card.attacker.0,
                defender: card.defender.0,
                block_status: match card.block_status {
                    SimulationBlockStatus::Unblocked => wire::SimulationBlockStatus::Unblocked,
                    SimulationBlockStatus::Blocked => wire::SimulationBlockStatus::Blocked,
                } as i32,
            })
            .collect(),
        blockers: value
            .blockers
            .iter()
            .map(|(blocker, attacker)| wire::SimulationBlocker {
                blocker: blocker.0,
                attacker: attacker.0,
            })
            .collect(),
    }
}

fn decode_combat(value: wire::SimulationCombat) -> Result<SimulationCombat, WireError> {
    if value.assigned_damage.len() > MAX_COMBAT_ANALYSIS_CARDS {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    Ok(SimulationCombat {
        damage_pending: value.damage_pending,
        assigned_damage: value
            .assigned_damage
            .into_iter()
            .map(super::analysis_action::decode_damage)
            .collect::<Result<_, _>>()?,
        stage: super::topology::decode_combat_stage(value.stage)?,
        attackers: value
            .attackers
            .into_iter()
            .map(|card| {
                Ok(SimulationAttacker {
                    attacker: AnalysisHandle(card.attacker),
                    defender: PlayerId(card.defender),
                    block_status: match wire::SimulationBlockStatus::try_from(card.block_status) {
                        Ok(wire::SimulationBlockStatus::Unblocked) => {
                            SimulationBlockStatus::Unblocked
                        }
                        Ok(wire::SimulationBlockStatus::Blocked) => SimulationBlockStatus::Blocked,
                        Ok(wire::SimulationBlockStatus::Unspecified) | Err(_) => {
                            return Err(error(WireErrorKind::UnsupportedVersion));
                        }
                    },
                })
            })
            .collect::<Result<_, WireError>>()?,
        blockers: value
            .blockers
            .into_iter()
            .map(|card| (AnalysisHandle(card.blocker), AnalysisHandle(card.attacker)))
            .collect(),
    })
}

fn encode_payment(value: &SimulationPayment) -> wire::SimulationPayment {
    wire::SimulationPayment {
        player: value.player.0,
        announcement: Some(super::analysis_abilities::encode_announcement(
            value.announcement,
        )),
        targets: super::analysis_abilities::encode_stack_targets(&value.targets),
        selected: value
            .selected
            .iter()
            .map(|mana| wire::ManaAction {
                source: mana.source.0,
                ordinal: mana.ordinal,
                mana: super::encode_pick_kind(mana.mana),
                mana_combination: super::encode_pick_combination(mana.mana),
                triggered_mana: None,
                sacrifice: mana.sacrifice.map(|object| object.0),
                counters_removed: mana.counters_removed,
            })
            .collect(),
        floating: value.floating.clone(),
    }
}

fn decode_cleanup(value: wire::CleanupDiscard) -> Result<SimulationCleanupDiscard, WireError> {
    if value.player == 0 || value.minimum > value.maximum || value.candidates.contains(&0) {
        return Err(error(WireErrorKind::InvalidId));
    }
    Ok(SimulationCleanupDiscard {
        player: PlayerId(value.player),
        minimum: value.minimum,
        maximum: value.maximum,
        candidates: value.candidates.into_iter().map(AnalysisHandle).collect(),
    })
}

fn decode_payment(value: wire::SimulationPayment) -> Result<SimulationPayment, WireError> {
    if value.player == 0
        || value
            .selected
            .iter()
            .any(|mana| mana.source == 0 || mana.sacrifice == Some(0))
    {
        return Err(error(WireErrorKind::InvalidId));
    }
    Ok(SimulationPayment {
        player: PlayerId(value.player),
        announcement: super::analysis_abilities::decode_announcement(required(
            value.announcement,
            "simulation.payment.announcement",
        )?)?,
        targets: super::analysis_abilities::decode_stack_targets(value.targets)?,
        selected: value
            .selected
            .into_iter()
            .map(|mana| {
                // This is a committed source. Trigger choices belong to the action.
                if mana.triggered_mana.is_some() {
                    return Err(error(WireErrorKind::InvalidDomain));
                }
                Ok(SimulationManaActivation {
                    source: AnalysisHandle(mana.source),
                    ordinal: mana.ordinal,
                    mana: super::decode_mana_pick(mana.mana, mana.mana_combination)?,
                    sacrifice: mana.sacrifice.map(AnalysisHandle),
                    counters_removed: mana.counters_removed,
                })
            })
            .collect::<Result<_, WireError>>()?,
        floating: value.floating,
    })
}

#[cfg(test)]
#[path = "analysis_simulation_tests.rs"]
mod tests;
