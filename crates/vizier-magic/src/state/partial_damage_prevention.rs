//! Applicability shared by damage evaluation and proposal validation.

use vizier_core::{NumericOverflow, ObjectId, PlayerId};

use super::{
    BlockStatus, CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE,
    CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE, CombatStage, DamageEvent, DamageRecipient,
    GameFlowState, GameInt, ObjectReference, PredicateId, TypedValue,
};

pub(crate) fn unblocked_attackers(flow: &GameFlowState) -> impl Iterator<Item = ObjectId> + '_ {
    flow.combat
        .as_ref()
        .filter(|combat| {
            matches!(
                combat.stage,
                CombatStage::BlockersDeclared | CombatStage::Damage | CombatStage::Complete
            )
        })
        .into_iter()
        .flat_map(|combat| combat.attackers.iter())
        .filter(|attacker| attacker.block_status == BlockStatus::Unblocked)
        .map(|attacker| attacker.attacker)
}

pub(crate) fn affected_player(
    damage: &DamageEvent,
    predicate: PredicateId,
    captures: &[TypedValue],
    flow: Option<&GameFlowState>,
) -> Result<Option<PlayerId>, NumericOverflow> {
    let (player, source, combat_only, minimum_exclusive) = match (predicate, captures) {
        (
            CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE,
            [TypedValue::Player(player), TypedValue::Object(source)],
        ) => (*player, source, false, GameInt::new(1)),
        (
            CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE,
            [
                TypedValue::Player(player),
                TypedValue::Object(source @ ObjectReference::Live(object)),
                TypedValue::Integer(unprevented),
            ],
        ) if *unprevented >= GameInt::ZERO
            && flow.is_some_and(|flow| {
                unblocked_attackers(flow).any(|attacker| attacker == *object)
            }) =>
        {
            (*player, source, true, *unprevented)
        }
        _ => return Ok(None),
    };
    Ok(
        (chosen_source_amount(damage, player, source, combat_only)? > minimum_exclusive)
            .then_some(player),
    )
}

pub(crate) fn chosen_source_amount(
    damage: &DamageEvent,
    player: PlayerId,
    source: &ObjectReference,
    combat_only: bool,
) -> Result<GameInt, NumericOverflow> {
    damage
        .assignments
        .iter()
        .filter(|assignment| &assignment.source == source && (!combat_only || assignment.combat))
        .flat_map(|assignment| assignment.recipients.iter())
        .filter_map(|recipient| match recipient {
            DamageRecipient::Player {
                player: recipient,
                amount,
                ..
            } if *recipient == player && *amount > GameInt::ZERO => Some(*amount),
            _ => None,
        })
        .try_fold(GameInt::ZERO, GameInt::checked_add)
}
