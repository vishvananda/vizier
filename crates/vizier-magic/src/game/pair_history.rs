//! Record each act of one object on another in the turn history: a block, a
//! crew or saddle payment and damage to an object. Each side keeps what it was
//! at that moment (rule 608.2i), so a later test of "by a Zombie" reads the
//! Zombie that blocked, whatever it is now.
//!
//! A pack that reads no act of this turn records none. Work for each event:
//! one face for each side of each act of the event.

#![forbid(clippy::wildcard_enum_match_arm)]
use std::sync::Arc;
use vizier_content_magic::TotalPowerCost;
use vizier_rules::PairAct;

use super::query::RulesQuery;
use super::turn_history::GameObservations;
use super::{EngineFault, filtered_history};
use crate::CardPack;
use crate::state::{
    AttackOrigin, CharacteristicRules, CombatStage, CombatState, DesignationState,
    HistoryObservation, HistoryObservationKind, MagicEventKind, MagicState, ObjectReference,
    RulesSource, StackAbilityState, TypedValue,
};

/// The query of the current rules flow of `game`, if the pack records acts.
fn query<'a>(
    state: &'a MagicState,
    pack: &'a CardPack,
    rules: &'a CharacteristicRules,
    game: crate::state::GameInstanceId,
) -> Result<Option<RulesQuery<'a>>, EngineFault> {
    if !pack.tracks_moves() {
        return Ok(None);
    }
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return Ok(None);
    };
    RulesQuery::for_flow(state, context.address(), pack, rules)
        .map(Some)
        .map_err(|_| EngineFault::ZoneTriggerRegion)
}

fn push_shared(
    query: RulesQuery<'_>,
    game: crate::state::GameInstanceId,
    act: PairAct,
    (actor, object): (&ObjectReference, &ObjectReference),
    (actor_face, object_face): (
        Arc<crate::state::HistoryMove>,
        Arc<crate::state::HistoryMove>,
    ),
    facts: &mut GameObservations,
) {
    facts.push(
        game,
        HistoryObservation {
            flow: query.address().flow,
            turn: query.active_flow().turn.turn,
            kind: HistoryObservationKind::Paired {
                act,
                actor: actor.clone(),
                object: object.clone(),
                actor_face,
                object_face,
            },
        },
    );
}

fn push(
    query: RulesQuery<'_>,
    game: crate::state::GameInstanceId,
    act: PairAct,
    (actor, object): (&ObjectReference, &ObjectReference),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let actor_face = Arc::new(filtered_history::characteristics(query, actor)?);
    let object_face = if actor == object {
        Arc::clone(&actor_face)
    } else {
        Arc::new(filtered_history::characteristics(query, object)?)
    };
    push_shared(
        query,
        game,
        act,
        (actor, object),
        (actor_face, object_face),
        facts,
    );
    Ok(())
}

/// The blocks that the new records of this designation change name (rule
/// 509.1).
pub(super) fn blocks(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    game: crate::state::GameInstanceId,
    (before, after): (&[DesignationState], &[DesignationState]),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let Some(query) = query(state, pack, rules, game)? else {
        return Ok(());
    };
    // Records of blocks are appended, never changed.
    for marker in after.get(before.len()..).unwrap_or_default() {
        if marker.kind != super::combat_opponents::MARKER {
            continue;
        }
        if let (RulesSource::Object(blocker), TypedValue::Object(attacker)) =
            (&marker.source, &marker.value)
        {
            let blocker_face = Arc::new(filtered_history::characteristics(query, blocker)?);
            let attacker_face = Arc::new(filtered_history::characteristics(query, attacker)?);
            if pack.watches_object_happenings() {
                push_shared(
                    query,
                    game,
                    PairAct::Blocks,
                    (blocker, attacker),
                    (Arc::clone(&blocker_face), Arc::clone(&attacker_face)),
                    facts,
                );
                push_shared(
                    query,
                    game,
                    PairAct::BlocksThisCombat,
                    (blocker, attacker),
                    (blocker_face, attacker_face),
                    facts,
                );
            } else {
                push_shared(
                    query,
                    game,
                    PairAct::Blocks,
                    (blocker, attacker),
                    (blocker_face, attacker_face),
                    facts,
                );
            }
        }
    }
    Ok(())
}

/// A permanent tapped to pay a crew or saddle cost crews or saddles the
/// source of the ability.
pub(super) fn crewed(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    game: crate::state::GameInstanceId,
    (ability, creature): (&StackAbilityState, &ObjectReference),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let Some(cost) = pack
        .catalog()
        .ability(ability.definition)
        .and_then(|definition| pack.catalog().total_power_cost(definition))
    else {
        return Ok(());
    };
    let act = match cost {
        TotalPowerCost::Crew(_) => PairAct::Crews,
        TotalPowerCost::Saddle(_) => PairAct::Saddles,
    };
    let Some(query) = query(state, pack, rules, game)? else {
        return Ok(());
    };
    push(query, game, act, (creature, &ability.source), facts)
}

/// Damage that a permanent dealt to an object (rule 120.3).
pub(super) fn damaged(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    game: crate::state::GameInstanceId,
    (source, recipient, combat): (&ObjectReference, &ObjectReference, bool),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let Some(query) = query(state, pack, rules, game)? else {
        return Ok(());
    };
    let act = if combat {
        PairAct::CombatDamage
    } else {
        PairAct::Damages
    };
    push(query, game, act, (source, recipient), facts)
}

const fn declares(before: &CombatState, after: &CombatState) -> bool {
    !matches!(before.stage, CombatStage::AttackersDeclared)
        && matches!(after.stage, CombatStage::AttackersDeclared)
}

/// Whether this change of the combat is an attack declaration.
pub(super) fn declares_attacks(before: Option<&CombatState>, after: Option<&CombatState>) -> bool {
    matches!((before, after), (Some(before), Some(after)) if declares(before, after))
}

/// Each creature that this attack declaration names attacks in this combat
/// (rule 508.1), also one that attacked in an earlier combat of the turn.
pub(super) fn declared(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &MagicEventKind,
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let MagicEventKind::CombatChanged {
        game,
        before: Some(before),
        after: Some(after),
        ..
    } = event
    else {
        return Ok(());
    };
    if !pack.watches_object_happenings() || !declares(before, after) {
        return Ok(());
    }
    let Some(query) = query(state, pack, rules, *game)? else {
        return Ok(());
    };
    for assignment in &after.attackers {
        if assignment.origin != AttackOrigin::Declared {
            continue;
        }
        let attacker = ObjectReference::Live(assignment.attacker);
        let act = PairAct::AttacksThisCombat;
        push(query, *game, act, (&attacker, &attacker), facts)?;
    }
    Ok(())
}
