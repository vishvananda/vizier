//! Rebind combat identity without replaying declarations or losing history.
use super::{
    AttackerAssignment, BlockStatus, BlockerAssignment, CombatDamageAssignment,
    CombatDamageRecipient, CombatState, DamageDivision, DamageStepState, DefenderRef,
};
use std::collections::BTreeSet;

/// A root-owned binding table. Implementations must preserve shared identities
/// and reject unauthorized or missing bindings. Mapping is not visibility policy.
pub trait CombatMapper<C, O, R, E, B> {
    type Combat;
    type Object;
    type Reference: Ord;
    type Event;
    type Band;
    type Error;
    /// # Errors
    /// Rejects a missing or unauthorized combat binding.
    fn combat(&mut self, value: &C) -> Result<Self::Combat, Self::Error>;
    /// # Errors
    /// Rejects a missing or unauthorized object binding.
    fn object(&mut self, value: &O) -> Result<Self::Object, Self::Error>;
    /// # Errors
    /// Rejects a missing or unauthorized reference binding.
    fn reference(&mut self, value: &R) -> Result<Self::Reference, Self::Error>;
    /// # Errors
    /// Rejects a missing or unauthorized event binding.
    fn event(&mut self, value: &E) -> Result<Self::Event, Self::Error>;
    /// # Errors
    /// Rejects a missing or unauthorized band binding.
    fn band(&mut self, value: &B) -> Result<Self::Band, Self::Error>;
}

pub type MappedCombat<C, O, R, E, B, M> = CombatState<
    <M as CombatMapper<C, O, R, E, B>>::Combat,
    <M as CombatMapper<C, O, R, E, B>>::Object,
    <M as CombatMapper<C, O, R, E, B>>::Reference,
    <M as CombatMapper<C, O, R, E, B>>::Event,
    <M as CombatMapper<C, O, R, E, B>>::Band,
>;

pub type CombatMappingResult<C, O, R, E, B, M> = Result<
    MappedCombat<C, O, R, E, B, M>,
    CombatMapError<<M as CombatMapper<C, O, R, E, B>>::Error>,
>;
type AttackerMappingResult<C, O, R, E, B, M> = Result<
    AttackerAssignment<
        <M as CombatMapper<C, O, R, E, B>>::Object,
        <M as CombatMapper<C, O, R, E, B>>::Reference,
        <M as CombatMapper<C, O, R, E, B>>::Event,
        <M as CombatMapper<C, O, R, E, B>>::Band,
    >,
    CombatMapError<<M as CombatMapper<C, O, R, E, B>>::Error>,
>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CombatMapError<E> {
    Binding(E),
    CollapsedBlockerHistory,
}

impl<E> From<E> for CombatMapError<E> {
    fn from(error: E) -> Self {
        Self::Binding(error)
    }
}

impl<C, O, R, E, B> CombatState<C, O, R, E, B> {
    /// Copies a complete combat through caller-owned identity bindings.
    /// The source is unchanged on error; a caller must stage its binding table
    /// if it also needs rollback of IDs allocated by the mapper.
    /// # Errors
    /// Returns rejected bindings or a mapping that merges distinct blockers.
    pub fn try_map_references<M: CombatMapper<C, O, R, E, B>>(
        &self,
        mapper: &mut M,
    ) -> CombatMappingResult<C, O, R, E, B, M> {
        let Self {
            id,
            phase_owner,
            attacking_players,
            defending_players,
            declared_defenders,
            player_attacks,
            had_attackers,
            stage,
            attackers,
            blockers,
            damage_step,
        } = self;
        Ok(CombatState {
            id: mapper.combat(id)?,
            phase_owner: *phase_owner,
            attacking_players: attacking_players.clone(),
            defending_players: defending_players.clone(),
            declared_defenders: declared_defenders.clone(),
            player_attacks: player_attacks.clone(),
            had_attackers: *had_attackers,
            stage: *stage,
            attackers: attackers
                .iter()
                .map(|value| map_attacker::<C, O, R, E, B, M>(value, mapper))
                .collect::<Result<_, _>>()?,
            blockers: blockers
                .iter()
                .map(|value| {
                    let BlockerAssignment {
                        blocker,
                        controller,
                        attackers,
                        origin,
                        declared_at,
                    } = value;
                    Ok(BlockerAssignment {
                        blocker: mapper.object(blocker)?,
                        controller: *controller,
                        attackers: attackers
                            .iter()
                            .map(|value| mapper.object(value))
                            .collect::<Result<_, _>>()?,
                        origin: *origin,
                        declared_at: mapper.event(declared_at)?,
                    })
                })
                .collect::<Result<_, M::Error>>()?,
            damage_step: damage_step
                .as_deref()
                .map(|value| map_damage::<C, O, R, E, B, M>(value, mapper).map(Box::new))
                .transpose()?,
        })
    }
}

fn map_defender<C, O, R, E, B, M: CombatMapper<C, O, R, E, B>>(
    value: &DefenderRef<R>,
    mapper: &mut M,
) -> Result<DefenderRef<M::Reference>, M::Error> {
    Ok(match value {
        DefenderRef::Player(player) => DefenderRef::Player(*player),
        DefenderRef::Planeswalker(reference) => {
            DefenderRef::Planeswalker(mapper.reference(reference)?)
        }
        DefenderRef::Battle(reference) => DefenderRef::Battle(mapper.reference(reference)?),
    })
}

fn map_attacker<C, O, R, E, B, M: CombatMapper<C, O, R, E, B>>(
    value: &AttackerAssignment<O, R, E, B>,
    mapper: &mut M,
) -> AttackerMappingResult<C, O, R, E, B, M> {
    let AttackerAssignment {
        attacker,
        controller,
        origin,
        declared_defender,
        current_defender,
        defending_player,
        declared_at,
        block_status,
        band,
        blockers_seen,
    } = value;
    let mut history = BTreeSet::new();
    for reference in blockers_seen {
        if !history.insert(mapper.reference(reference)?) {
            return Err(CombatMapError::CollapsedBlockerHistory);
        }
    }
    Ok(AttackerAssignment {
        attacker: mapper.object(attacker)?,
        controller: *controller,
        origin: *origin,
        declared_defender: map_defender::<C, O, R, E, B, M>(declared_defender, mapper)?,
        current_defender: current_defender
            .as_ref()
            .map(|value| map_defender::<C, O, R, E, B, M>(value, mapper))
            .transpose()?,
        defending_player: *defending_player,
        declared_at: mapper.event(declared_at)?,
        block_status: match block_status {
            BlockStatus::Unblocked => BlockStatus::Unblocked,
            BlockStatus::BecameBlocked { event } => BlockStatus::BecameBlocked {
                event: mapper.event(event)?,
            },
        },
        band: band.as_ref().map(|value| mapper.band(value)).transpose()?,
        blockers_seen: history,
    })
}

fn map_damage<C, O, R, E, B, M: CombatMapper<C, O, R, E, B>>(
    value: &DamageStepState<O, R>,
    mapper: &mut M,
) -> Result<DamageStepState<M::Object, M::Reference>, M::Error> {
    let DamageStepState {
        kind,
        assignment_phase,
        first_step_occurred,
        first_step_non_strikers,
        assignments,
    } = value;
    Ok(DamageStepState {
        kind: *kind,
        assignment_phase: *assignment_phase,
        first_step_occurred: *first_step_occurred,
        first_step_non_strikers: first_step_non_strikers
            .iter()
            .map(|value| mapper.object(value))
            .collect::<Result<_, _>>()?,
        assignments: assignments
            .iter()
            .map(|value| {
                let CombatDamageAssignment { source, recipients } = value;
                Ok(CombatDamageAssignment {
                    source: mapper.object(source)?,
                    recipients: recipients
                        .iter()
                        .map(|value| {
                            let DamageDivision { recipient, amount } = value;
                            Ok(DamageDivision {
                                amount: *amount,
                                recipient: match recipient {
                                    CombatDamageRecipient::Object(reference) => {
                                        CombatDamageRecipient::Object(mapper.reference(reference)?)
                                    }
                                    CombatDamageRecipient::Defender(defender) => {
                                        CombatDamageRecipient::Defender(map_defender::<
                                            C,
                                            O,
                                            R,
                                            E,
                                            B,
                                            M,
                                        >(
                                            defender, mapper
                                        )?)
                                    }
                                },
                            })
                        })
                        .collect::<Result<_, M::Error>>()?,
                })
            })
            .collect::<Result<_, M::Error>>()?,
    })
}

#[cfg(test)]
#[path = "entity_combat_mapping_tests.rs"]
mod tests;
