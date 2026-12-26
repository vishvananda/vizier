#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    AttackOrigin, AttackerAssignment, BlockOrigin, BlockStatus, BlockerAssignment,
    CombatDamageAssignment, CombatDamageRecipient, CombatState, DamageDivision, DamageStepKind,
    DamageStepState, DefenderRef, EventSeq, GameInt, WireError, core, decode_band_id,
    decode_combat_id, decode_combat_stage, decode_object_id, decode_player, decode_reference,
    encode_band_id, encode_combat_id, encode_combat_stage, encode_object_id, encode_player,
    encode_reference, required, wire,
};
use vizier_magic::state::DamageAssignmentPhase;

pub(crate) fn encode_combat(value: &CombatState) -> wire::CombatState {
    let CombatState {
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
    } = value;
    wire::CombatState {
        id: Some(encode_combat_id(*id)),
        phase_owner: Some(encode_player(*phase_owner)),
        attacking_players: attacking_players
            .iter()
            .copied()
            .map(encode_player)
            .collect(),
        defending_players: defending_players
            .iter()
            .copied()
            .map(encode_player)
            .collect(),
        declared_defenders: declared_defenders
            .iter()
            .copied()
            .map(encode_player)
            .collect(),
        player_attacks: player_attacks
            .iter()
            .map(|(attacker, defender)| wire::PlayerAttack {
                attacker: Some(encode_player(*attacker)),
                defender: Some(encode_player(*defender)),
            })
            .collect(),
        had_attackers: *had_attackers,
        stage: encode_combat_stage(*stage),
        attackers: attackers.iter().map(encode_attacker_assignment).collect(),
        blockers: blockers.iter().map(encode_blocker_assignment).collect(),
        damage_step: damage_step.as_deref().map(encode_damage_step),
    }
}

pub(crate) fn encode_attacker_assignment(value: &AttackerAssignment) -> wire::AttackerAssignment {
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
    wire::AttackerAssignment {
        attacker: Some(encode_object_id(*attacker)),
        controller: Some(encode_player(*controller)),
        origin: encode_attack_origin(*origin),
        declared_defender: Some(encode_defender(declared_defender)),
        current_defender: current_defender.as_ref().map(encode_defender),
        defending_player: Some(encode_player(*defending_player)),
        declared_at: Some(core::EventSeq {
            value: declared_at.0,
        }),
        block_status: Some(encode_block_status(*block_status)),
        band: band.map(encode_band_id),
        blockers_seen: blockers_seen.iter().map(encode_reference).collect(),
    }
}

pub(crate) fn encode_blocker_assignment(value: &BlockerAssignment) -> wire::BlockerAssignment {
    let BlockerAssignment {
        blocker,
        controller,
        attackers,
        origin,
        declared_at,
    } = value;
    wire::BlockerAssignment {
        blocker: Some(encode_object_id(*blocker)),
        controller: Some(encode_player(*controller)),
        attackers: attackers.iter().copied().map(encode_object_id).collect(),
        origin: encode_block_origin(*origin),
        declared_at: Some(core::EventSeq {
            value: declared_at.0,
        }),
    }
}

pub(crate) fn encode_defender(value: &DefenderRef) -> wire::DefenderReference {
    use wire::defender_reference::Kind;
    let kind = match value {
        DefenderRef::Player(player) => Kind::Player(encode_player(*player)),
        DefenderRef::Planeswalker(object) => Kind::Planeswalker(encode_reference(object)),
        DefenderRef::Battle(object) => Kind::Battle(encode_reference(object)),
    };
    wire::DefenderReference { kind: Some(kind) }
}

pub(crate) fn encode_block_status(value: BlockStatus) -> wire::BlockStatus {
    use wire::block_status::Kind;
    let kind = match value {
        BlockStatus::Unblocked => Kind::Unblocked(wire::Empty {}),
        BlockStatus::BecameBlocked { event } => {
            Kind::BecameBlocked(core::EventSeq { value: event.0 })
        }
    };
    wire::BlockStatus { kind: Some(kind) }
}

pub(crate) fn encode_damage_step(value: &DamageStepState) -> wire::DamageStepState {
    let DamageStepState {
        kind,
        assignment_phase,
        first_step_occurred,
        first_step_non_strikers,
        assignments,
    } = value;
    wire::DamageStepState {
        kind: encode_damage_step_kind(*kind),
        assignment_phase: match assignment_phase {
            DamageAssignmentPhase::Combined => wire::DamageAssignmentPhase::Combined as i32,
            DamageAssignmentPhase::Attackers => wire::DamageAssignmentPhase::Attackers as i32,
            DamageAssignmentPhase::Blockers => wire::DamageAssignmentPhase::Blockers as i32,
        },
        first_step_occurred: *first_step_occurred,
        first_step_non_strikers: first_step_non_strikers
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        assignments: assignments
            .iter()
            .map(
                |CombatDamageAssignment { source, recipients }| wire::CombatDamageAssignment {
                    source: Some(encode_object_id(*source)),
                    recipients: recipients.iter().map(encode_damage_division).collect(),
                },
            )
            .collect(),
    }
}

pub(crate) fn encode_damage_division(value: &DamageDivision) -> wire::DamageDivision {
    use wire::damage_division::Recipient;
    let DamageDivision { recipient, amount } = value;
    let recipient = match recipient {
        CombatDamageRecipient::Object(object) => Recipient::Object(encode_reference(object)),
        CombatDamageRecipient::Defender(defender) => Recipient::Defender(encode_defender(defender)),
    };
    wire::DamageDivision {
        recipient: Some(recipient),
        amount: amount.get(),
    }
}

pub(crate) fn decode_combat(value: wire::CombatState) -> Result<CombatState, WireError> {
    value
        .attackers
        .iter()
        .try_fold(0usize, |total, attacker| {
            total
                .checked_add(attacker.blockers_seen.len())
                .filter(|total| *total <= 16_384)
        })
        .ok_or_else(|| {
            WireError::new(
                crate::WireErrorKind::CollectionTooLarge,
                "combat.blockers_seen",
            )
        })?;
    Ok(CombatState {
        id: decode_combat_id(value.id, "combat.id")?,
        phase_owner: decode_player(required(value.phase_owner, "combat.phase_owner")?),
        attacking_players: value
            .attacking_players
            .into_iter()
            .map(decode_player)
            .collect(),
        defending_players: value
            .defending_players
            .into_iter()
            .map(decode_player)
            .collect(),
        declared_defenders: value
            .declared_defenders
            .into_iter()
            .map(decode_player)
            .collect(),
        player_attacks: value
            .player_attacks
            .into_iter()
            .map(|attack| {
                Ok((
                    decode_player(required(attack.attacker, "player_attack.attacker")?),
                    decode_player(required(attack.defender, "player_attack.defender")?),
                ))
            })
            .collect::<Result<_, WireError>>()?,
        had_attackers: value.had_attackers,
        stage: decode_combat_stage(value.stage)?,
        attackers: value
            .attackers
            .into_iter()
            .map(decode_attacker_assignment)
            .collect::<Result<_, WireError>>()?,
        blockers: value
            .blockers
            .into_iter()
            .map(decode_blocker_assignment)
            .collect::<Result<_, WireError>>()?,
        damage_step: value
            .damage_step
            .map(decode_damage_step)
            .transpose()?
            .map(Box::new),
    })
}

pub(crate) fn decode_attacker_assignment(
    value: wire::AttackerAssignment,
) -> Result<AttackerAssignment, WireError> {
    Ok(AttackerAssignment {
        attacker: decode_object_id(required(value.attacker, "attacker.object")?)?,
        controller: decode_player(required(value.controller, "attacker.controller")?),
        origin: decode_attack_origin(value.origin)?,
        declared_defender: decode_defender(required(
            value.declared_defender,
            "attacker.declared_defender",
        )?)?,
        current_defender: value.current_defender.map(decode_defender).transpose()?,
        defending_player: decode_player(required(
            value.defending_player,
            "attacker.defending_player",
        )?),
        declared_at: EventSeq(required(value.declared_at, "attacker.declared_at")?.value),
        block_status: decode_block_status(required(value.block_status, "attacker.block_status")?)?,
        band: value
            .band
            .map(|value| decode_band_id(Some(value), "attacker.band"))
            .transpose()?,
        blockers_seen: decode_blocker_history(value.blockers_seen)?,
    })
}

fn decode_blocker_history(
    values: Vec<wire::ObjectReference>,
) -> Result<std::collections::BTreeSet<vizier_magic::state::ObjectReference>, WireError> {
    if values.len() > 16_384 {
        return Err(WireError::new(
            crate::WireErrorKind::CollectionTooLarge,
            "attacker.blockers_seen",
        ));
    }
    let mut history = std::collections::BTreeSet::new();
    for value in values {
        let value = decode_reference(value)?;
        if history.last().is_some_and(|previous| *previous >= value) {
            return Err(WireError::new(
                crate::WireErrorKind::InvalidDomain,
                "attacker.blockers_seen",
            ));
        }
        history.insert(value);
    }
    Ok(history)
}

pub(crate) fn decode_blocker_assignment(
    value: wire::BlockerAssignment,
) -> Result<BlockerAssignment, WireError> {
    Ok(BlockerAssignment {
        blocker: decode_object_id(required(value.blocker, "blocker.object")?)?,
        controller: decode_player(required(value.controller, "blocker.controller")?),
        attackers: value
            .attackers
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        origin: decode_block_origin(value.origin)?,
        declared_at: EventSeq(required(value.declared_at, "blocker.declared_at")?.value),
    })
}

pub(crate) fn decode_defender(value: wire::DefenderReference) -> Result<DefenderRef, WireError> {
    use wire::defender_reference::Kind;
    match required(value.kind, "defender.kind")? {
        Kind::Player(player) => Ok(DefenderRef::Player(decode_player(player))),
        Kind::Planeswalker(object) => Ok(DefenderRef::Planeswalker(decode_reference(object)?)),
        Kind::Battle(object) => Ok(DefenderRef::Battle(decode_reference(object)?)),
    }
}

pub(crate) fn decode_block_status(value: wire::BlockStatus) -> Result<BlockStatus, WireError> {
    use wire::block_status::Kind;
    match required(value.kind, "block_status.kind")? {
        Kind::Unblocked(_) => Ok(BlockStatus::Unblocked),
        Kind::BecameBlocked(event) => Ok(BlockStatus::BecameBlocked {
            event: EventSeq(event.value),
        }),
    }
}

pub(crate) fn decode_damage_step(
    value: wire::DamageStepState,
) -> Result<DamageStepState, WireError> {
    Ok(DamageStepState {
        kind: decode_damage_step_kind(value.kind)?,
        assignment_phase: match wire::DamageAssignmentPhase::try_from(value.assignment_phase) {
            Ok(wire::DamageAssignmentPhase::Combined) => DamageAssignmentPhase::Combined,
            Ok(wire::DamageAssignmentPhase::Attackers) => DamageAssignmentPhase::Attackers,
            Ok(wire::DamageAssignmentPhase::Blockers) => DamageAssignmentPhase::Blockers,
            Err(_) => {
                return Err(WireError::new(
                    super::super::WireErrorKind::UnknownEnum,
                    "damage_step.assignment_phase",
                ));
            }
        },
        first_step_occurred: value.first_step_occurred,
        first_step_non_strikers: value
            .first_step_non_strikers
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        assignments: value
            .assignments
            .into_iter()
            .map(|assignment| {
                Ok(CombatDamageAssignment {
                    source: decode_object_id(required(
                        assignment.source,
                        "damage_assignment.source",
                    )?)?,
                    recipients: assignment
                        .recipients
                        .into_iter()
                        .map(decode_damage_division)
                        .collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, WireError>>()?,
    })
}

pub(crate) fn decode_damage_division(
    value: wire::DamageDivision,
) -> Result<DamageDivision, WireError> {
    use wire::damage_division::Recipient;
    let recipient = match required(value.recipient, "damage_division.recipient")? {
        Recipient::Object(object) => CombatDamageRecipient::Object(decode_reference(object)?),
        Recipient::Defender(defender) => {
            CombatDamageRecipient::Defender(decode_defender(defender)?)
        }
    };
    Ok(DamageDivision {
        recipient,
        amount: GameInt::new(value.amount),
    })
}

pub(crate) fn encode_attack_origin(value: AttackOrigin) -> i32 {
    match value {
        AttackOrigin::Declared => wire::AttackOrigin::Declared as i32,
        AttackOrigin::PutAttacking => wire::AttackOrigin::PutAttacking as i32,
        AttackOrigin::EffectMadeAttacking => wire::AttackOrigin::EffectMadeAttacking as i32,
        AttackOrigin::PutAttackingStated => wire::AttackOrigin::PutAttackingStated as i32,
        AttackOrigin::PutAttackingSide => wire::AttackOrigin::PutAttackingSide as i32,
        AttackOrigin::Reselecting => wire::AttackOrigin::Reselecting as i32,
    }
}

pub(crate) fn decode_attack_origin(value: i32) -> Result<AttackOrigin, WireError> {
    match wire::AttackOrigin::try_from(value) {
        Ok(wire::AttackOrigin::Declared) => Ok(AttackOrigin::Declared),
        Ok(wire::AttackOrigin::PutAttacking) => Ok(AttackOrigin::PutAttacking),
        Ok(wire::AttackOrigin::EffectMadeAttacking) => Ok(AttackOrigin::EffectMadeAttacking),
        Ok(wire::AttackOrigin::PutAttackingStated) => Ok(AttackOrigin::PutAttackingStated),
        Ok(wire::AttackOrigin::PutAttackingSide) => Ok(AttackOrigin::PutAttackingSide),
        Ok(wire::AttackOrigin::Reselecting) => Ok(AttackOrigin::Reselecting),
        Ok(wire::AttackOrigin::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "attacker.origin",
        )),
    }
}

pub(crate) fn encode_block_origin(value: BlockOrigin) -> i32 {
    match value {
        BlockOrigin::Declared => wire::BlockOrigin::Declared as i32,
        BlockOrigin::PutBlocking => wire::BlockOrigin::PutBlocking as i32,
        BlockOrigin::EffectMadeBlocking => wire::BlockOrigin::EffectMadeBlocking as i32,
    }
}

pub(crate) fn decode_block_origin(value: i32) -> Result<BlockOrigin, WireError> {
    match wire::BlockOrigin::try_from(value) {
        Ok(wire::BlockOrigin::Declared) => Ok(BlockOrigin::Declared),
        Ok(wire::BlockOrigin::PutBlocking) => Ok(BlockOrigin::PutBlocking),
        Ok(wire::BlockOrigin::EffectMadeBlocking) => Ok(BlockOrigin::EffectMadeBlocking),
        Ok(wire::BlockOrigin::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "blocker.origin",
        )),
    }
}

pub(crate) fn encode_damage_step_kind(value: DamageStepKind) -> i32 {
    match value {
        DamageStepKind::FirstStrike => wire::DamageStepKind::FirstStrike as i32,
        DamageStepKind::Regular => wire::DamageStepKind::Regular as i32,
    }
}

pub(crate) fn decode_damage_step_kind(value: i32) -> Result<DamageStepKind, WireError> {
    match wire::DamageStepKind::try_from(value) {
        Ok(wire::DamageStepKind::FirstStrike) => Ok(DamageStepKind::FirstStrike),
        Ok(wire::DamageStepKind::Regular) => Ok(DamageStepKind::Regular),
        Ok(wire::DamageStepKind::Unspecified) | Err(_) => Err(WireError::new(
            super::super::WireErrorKind::UnknownEnum,
            "damage_step.kind",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{decode_damage_step, wire};

    #[test]
    fn damage_step_rejects_an_unknown_assignment_phase() {
        let step = wire::DamageStepState {
            kind: wire::DamageStepKind::Regular as i32,
            assignment_phase: i32::MAX,
            ..Default::default()
        };
        assert_eq!(
            decode_damage_step(step)
                .expect_err("unknown assignment phase")
                .kind,
            super::super::super::WireErrorKind::UnknownEnum,
        );
    }
}
