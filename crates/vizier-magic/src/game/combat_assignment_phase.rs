//! CR 510.1 orders combat assignments when a source's assignment turns it face up.

use std::borrow::Cow;

use super::{CombatAssignmentError, EngineFault, MagicEngine, resolution};
use crate::game::face_down_cast;
use crate::state::{BlockStatus, CombatState, DamageAssignmentPhase, MagicEventKind};
use vizier_core::{CheckedI64, ObjectId};

pub(super) fn open(
    calculation: &mut Cow<'_, MagicEngine>,
    combat: &mut CombatState,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<bool, CombatAssignmentError> {
    use CombatAssignmentError::Faulted;
    if calculation
        .state
        .has_face_down_rule(face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS)
        && resolution::combat_participants(combat)
            .into_iter()
            .any(|object| face_down_cast::reveal_mutation(calculation, object).is_some())
    {
        combat
            .damage_step
            .as_mut()
            .ok_or(Faulted(EngineFault::CombatDamageStep))?
            .assignment_phase = DamageAssignmentPhase::Attackers;
        reveal_assigners(calculation, combat, mutations).map_err(Faulted)?;
    }
    if !calculation
        .combat_damage_authorities(combat)
        .map_err(Faulted)?
        .is_empty()
    {
        return Ok(true);
    }
    advance_attackers(calculation, combat, mutations)
}

pub(super) fn advance_attackers(
    calculation: &mut Cow<'_, MagicEngine>,
    combat: &mut CombatState,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<bool, CombatAssignmentError> {
    use CombatAssignmentError::Faulted;
    let step = combat
        .damage_step
        .as_ref()
        .ok_or(Faulted(EngineFault::CombatDamageStep))?;
    if step.assignment_phase != DamageAssignmentPhase::Attackers {
        return Ok(false);
    }
    // Freeze the automatic and chosen attacker divisions before any blocker
    // turns face up. Later changes to a blocker's toughness cannot reprice trample.
    let assignments = calculation.collect_combat_assignments(combat)?;
    let step = combat.damage_step.as_mut().expect("validated damage step");
    step.assignments = assignments;
    step.assignment_phase = DamageAssignmentPhase::Blockers;
    reveal_assigners(calculation, combat, mutations).map_err(Faulted)?;
    Ok(!calculation
        .combat_damage_authorities(combat)
        .map_err(Faulted)?
        .is_empty())
}

fn reveal_assigners(
    calculation: &mut Cow<'_, MagicEngine>,
    combat: &CombatState,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let step = combat
        .damage_step
        .as_ref()
        .ok_or(EngineFault::CombatDamageStep)?;
    let eligible = calculation.combat_damage_sources(combat)?;
    let objects: Vec<ObjectId> = match step.assignment_phase {
        DamageAssignmentPhase::Combined => return Ok(()),
        DamageAssignmentPhase::Attackers => combat
            .attackers
            .iter()
            .filter(|attacker| {
                combat
                    .blockers
                    .iter()
                    .any(|blocker| blocker.attackers.contains(&attacker.attacker))
                    || (attacker.current_defender.is_some()
                        && (attacker.block_status == BlockStatus::Unblocked
                            || calculation.object_has_keyword(attacker.attacker, "Trample")))
            })
            .map(|attacker| attacker.attacker)
            .collect(),
        DamageAssignmentPhase::Blockers => combat
            .blockers
            .iter()
            .filter(|blocker| !blocker.attackers.is_empty())
            .map(|blocker| blocker.blocker)
            .collect(),
    };
    let mut reveals = Vec::new();
    for object in objects {
        if eligible.contains(&object)
            && face_down_cast::reveal_mutation(calculation, object).is_some()
            && calculation.combat_damage_assignment_amount(object)? > CheckedI64::ZERO
        {
            reveals.push(object);
        }
    }
    face_down_cast::apply_combat_reveals(calculation, reveals, mutations)
}
