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
    CharacteristicRules, DesignationState, HistoryObservation, HistoryObservationKind, MagicState,
    ObjectReference, RulesSource, StackAbilityState, TypedValue,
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

fn push(
    query: RulesQuery<'_>,
    game: crate::state::GameInstanceId,
    act: PairAct,
    (actor, object): (&ObjectReference, &ObjectReference),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    facts.push(
        game,
        HistoryObservation {
            flow: query.address().flow,
            turn: query.active_flow().turn.turn,
            kind: HistoryObservationKind::Paired {
                act,
                actor: actor.clone(),
                object: object.clone(),
                actor_face: Arc::new(filtered_history::characteristics(query, actor)?),
                object_face: Arc::new(filtered_history::characteristics(query, object)?),
            },
        },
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
            push(query, game, PairAct::Blocks, (blocker, attacker), facts)?;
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
    (source, recipient): (&ObjectReference, &ObjectReference),
    facts: &mut GameObservations,
) -> Result<(), EngineFault> {
    let Some(query) = query(state, pack, rules, game)? else {
        return Ok(());
    };
    push(query, game, PairAct::Damages, (source, recipient), facts)
}
