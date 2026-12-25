//! The delayed ability of each use of a granted play permission (rules 601.3
//! and 603.7): "when you play a card this way, ...". The grant makes one
//! registration for each card that it names, which watches that incarnation
//! of the card and the player that the grant permits. The play that uses the grant states the fact as one event,
//! and the registration of the card triggers on it. A card can be played once,
//! because the play ends the incarnation.
//!
//! Work: one pass over the active effects for each use of a grant, and one for
//! each such event.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, ProgramId};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::schedule::{DelayedTriggerSpec, GRANT_USE_SCHEDULE};
use super::triggers::ObservedTrigger;
use crate::state::{
    CommittedEvent, EffectId, EffectKind, EffectState, MagicEventKind, MagicState, ObjectReference,
    PerformedKeywordAction, RulesSource, TypedValue,
};

/// The registration for one card that a grant names.
pub(super) fn watch(
    engine: RulesQuery<'_>,
    id: EffectId,
    (source, controller, program): (&ObjectReference, PlayerId, ProgramId),
    (ability, card, player): (AbilityDefId, ObjectId, PlayerId),
    duration: crate::state::Duration,
) -> Result<MagicEventKind, EngineFault> {
    Ok(super::schedule::effect_event(
        engine,
        id,
        DelayedTriggerSpec {
            source: source.clone(),
            controller,
            program,
            ability: super::schedule::armed_program(engine, ability)?,
            event_kind: GRANT_USE_SCHEDULE,
            captured: vec![
                TypedValue::Object(ObjectReference::Live(card)),
                TypedValue::Player(player),
            ],
            cancellation_cost: None,
            duration,
        },
    ))
}

/// Whether the values of a registration name this card and this player. A
/// play of the card by another player, who has a permission of their own, is
/// no play by this grant.
fn names_play(captured: &[TypedValue], card: ObjectId, player: PlayerId) -> bool {
    matches!(captured,
        [TypedValue::Object(ObjectReference::Live(watched)), TypedValue::Player(permitted)]
            if *watched == card && *permitted == player)
}

/// The registrations that watch a play of this card by this player.
fn watching<'a>(
    engine: RulesQuery<'a>,
    card: ObjectId,
    player: PlayerId,
) -> impl Iterator<Item = (&'a EffectState, AbilityDefId)> {
    engine.effects().filter_map(move |(_, effect)| {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            return None;
        };
        (delayed.event_kind == GRANT_USE_SCHEDULE
            && names_play(&effect.captured, card, player)
            && engine.duration_active(&effect.duration))
        .then_some((effect, delayed.ability))
    })
}

/// The event of a use of the grants of `player` for this card, when some
/// registration watches it and a grant that `names` it is used.
pub(super) fn used(
    engine: RulesQuery<'_>,
    player: PlayerId,
    card: ObjectId,
    names: &dyn Fn(&EffectState) -> bool,
) -> Vec<MagicEventKind> {
    if watching(engine, card, player).next().is_none() || !engine.effects().any(|(_, e)| names(e)) {
        return Vec::new();
    }
    vec![MagicEventKind::KeywordActionPerformed {
        game: engine.address().game,
        player,
        action: PerformedKeywordAction::UsePlayPermission,
        amount: 0,
        object: Some(card),
        other: None,
    }]
}

/// The triggers of one use.
pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let MagicEventKind::KeywordActionPerformed {
        action: PerformedKeywordAction::UsePlayPermission,
        object: Some(card),
        player,
        ..
    } = &event.kind
    else {
        return Ok(());
    };
    let query = queries
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    for (effect, ability) in watching(query, *card, *player) {
        let ability = query
            .pack
            .catalog()
            .ability(ability)
            .ok_or(EngineFault::AbilityDefinition)?;
        let (Some(controller), RulesSource::Object(source)) = (effect.controller, &effect.source)
        else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: source.clone(),
            controller,
            caused_by: event.sequence,
            captured: Vec::new(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // No printed pair of cards gives two players a permission for the card
    // that a grant of this kind names, so the two readings are tested here.
    #[test]
    fn a_registration_fires_for_the_player_of_its_grant_only() {
        let card = |slot| ObjectId::from_parts(slot, 1);
        let captured = [
            TypedValue::Object(ObjectReference::Live(card(7))),
            TypedValue::Player(PlayerId(1)),
        ];
        assert!(names_play(&captured, card(7), PlayerId(1)));
        assert!(!names_play(&captured, card(7), PlayerId(2)));
        assert!(!names_play(&captured, card(8), PlayerId(1)));
    }
}
