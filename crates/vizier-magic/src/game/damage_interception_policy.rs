//! A resolving spell can forbid interception of its damage to creatures.

use std::{borrow::Cow, collections::BTreeSet};

use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Operation, ProposalKind};

use super::{EngineFault, query::RulesQuery, query_environment::RulesEnvironment};
use crate::state::{
    ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE,
    CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE, CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE,
    DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE, DamageEvent, DamageRecipient, EffectId, EffectKind,
    MagicEventKind, ObjectReference, ObjectRole, TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE,
    proposal_interceptions,
};

pub(super) fn forbids_creature_interception(
    query: &RulesQuery<'_>,
    source: &ObjectReference,
) -> bool {
    let Some(ObjectRole::Spell(spell)) = query.reference_object(source).map(|object| &object.role)
    else {
        return false;
    };
    query
        .pack
        .catalog()
        .program(spell.program)
        .is_some_and(|program| {
            // The top-level action declares a property of damage from this spell.
            // Its IR is also present when a damage choice is rebuilt from PlayerView.
            program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::DealTargetDamageUnpreventableIfCreature,
                        ..
                    }
                )
            })
        })
}

pub(super) fn is_creature(query: &RulesQuery<'_>, object: ObjectId) -> Result<bool, EngineFault> {
    let creature = query
        .pack
        .creature_type()
        .ok_or(EngineFault::Characteristics)?;
    let current = query
        .current_characteristics_shared(object)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(current.type_line.card_types.contains(&creature))
}

type Excluded = Vec<(usize, usize, DamageRecipient)>;

fn excluded(query: &RulesQuery<'_>, damage: &DamageEvent) -> Result<Excluded, EngineFault> {
    let mut excluded = Vec::new();
    for (assignment_index, assignment) in damage.assignments.iter().enumerate() {
        if assignment.combat || !forbids_creature_interception(query, &assignment.source) {
            continue;
        }
        for (index, recipient) in assignment.recipients.iter().copied().enumerate() {
            if let DamageRecipient::Object { object, .. } = recipient
                && is_creature(query, object)?
            {
                excluded.push((assignment_index, index, recipient));
            }
        }
    }
    Ok(excluded)
}

fn remove(damage: &mut DamageEvent, excluded: &Excluded) {
    for &(assignment, recipient, _) in excluded.iter().rev() {
        damage.assignments[assignment].recipients.remove(recipient);
    }
}

pub(super) fn interceptable<'a>(
    query: &RulesQuery<'_>,
    damage: &'a DamageEvent,
) -> Result<Cow<'a, DamageEvent>, EngineFault> {
    let excluded = excluded(query, damage)?;
    if excluded.is_empty() {
        return Ok(Cow::Borrowed(damage));
    }
    let mut damage = damage.clone();
    remove(&mut damage, &excluded);
    damage
        .assignments
        .retain(|assignment| !assignment.recipients.is_empty());
    Ok(Cow::Owned(damage))
}

/// Interceptions change recipients in their existing assignments and can append
/// new assignments. Protected recipients stay with their original source.
pub(super) fn apply(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
    intercept: impl FnOnce(&mut DamageEvent) -> Result<(), EngineFault>,
) -> Result<(), EngineFault> {
    let excluded = excluded(query, damage)?;
    remove(damage, &excluded);
    let result = intercept(damage);
    for (assignment, index, recipient) in excluded {
        let recipients = &mut damage.assignments[assignment].recipients;
        recipients.insert(index.min(recipients.len()), recipient);
    }
    result
}

/// The commit gate still tests the original damage for replacement effects
/// other than redirection. Compare applicable effect IDs only when the spell
/// changes which packets a prevention or redirection effect can touch.
pub(super) fn inapplicable_proposals(
    state: &crate::state::MagicState,
    queries: RulesEnvironment<'_>,
    event: &MagicEventKind,
) -> Result<BTreeSet<EffectId>, EngineFault> {
    let MagicEventKind::DamageDealt(damage) = event else {
        return Ok(BTreeSet::new());
    };
    let query = queries.query(state);
    let eligible = interceptable(&query, damage)?;
    // A static rule against prevention is no effect of the state, so the
    // commit gate learns of it here (rule 615.12).
    let preventable = if query.pack.forbids_damage_prevention() {
        super::damage_prevention_prohibition::preventable(&query, &eligible)
    } else {
        Cow::Borrowed(eligible.as_ref())
    };
    if matches!(
        (&eligible, &preventable),
        (Cow::Borrowed(_), Cow::Borrowed(_))
    ) {
        return Ok(BTreeSet::new());
    }
    let applicable = |damage: &DamageEvent| {
        proposal_interceptions(
            state,
            &MagicEventKind::DamageDealt(damage.clone()),
            ProposalKind::Damage,
            &BTreeSet::new(),
        )
        .into_iter()
        .map(|proposal| proposal.effect)
        .collect::<BTreeSet<_>>()
    };
    let remaining = applicable(&eligible);
    let prevention = applicable(&preventable);
    Ok(
        proposal_interceptions(state, event, ProposalKind::Damage, &BTreeSet::new())
            .into_iter()
            .map(|proposal| proposal.effect)
            .filter(|effect| {
                query.effect(*effect).is_some_and(|value| {
                    if matches!(value.kind, EffectKind::Prevention(_)) {
                        return !prevention.contains(effect);
                    }
                    !remaining.contains(effect)
                        && matches!(&value.kind, EffectKind::Replacement(replacement)
                        if matches!(replacement.predicate, Some(
                            ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE
                                | CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE
                                | CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE
                                | CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE
                                | CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE
                                | DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE
                                | TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE
                                | crate::state::UNBLOCKED_COMBAT_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE
                        )))
                })
            })
            .collect(),
    )
}
