//! Observe each land play at the commit of its usage record (CR 305.2 and
//! 603.2).
//!
//! An observer with the `CardPlayed` mark sees every play of the players in
//! its scope. An unmarked observer sees its controller's later plays only:
//! "if it wasn't the first land you played this turn" (CR 603.4).
//!
//! Work for each land play: one pass over the battlefield's abilities, and
//! none when no ability of the pack watches a land play.

use vizier_content_magic::{
    AbilityDefId, AbilityZone, SourceTapCondition, TargetObjectDomain, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};
use vizier_core::{EventSeq, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::state::{
    CardSubstrate, ObjectLocation, ObjectReference, ObjectRole, ObjectState, PlayerTurnUsage,
    Representation, TypedValue, VirtualObjectKind, ZoneKind,
};

pub(super) struct LandPlayObservation<'a> {
    pub(super) player: PlayerId,
    pub(super) before: &'a PlayerTurnUsage,
    pub(super) after: &'a PlayerTurnUsage,
    pub(super) caused_by: EventSeq,
    /// Where the land was before the play put it onto the battlefield.
    pub(super) from: Option<ObjectLocation>,
    /// The permanent that the played land became.
    pub(super) land: Option<ObjectReference>,
}

/// Keep the overflow check even when no trigger watches land plays.
pub(super) fn needs_observation(
    pack: &crate::CardPack,
    before: &PlayerTurnUsage,
    trigger_mask: Option<u32>,
) -> bool {
    use crate::state::battlefield_trigger_bits as tb;

    before.lands_played.get() == i64::MAX
        || (pack.watches_land_plays()
            && trigger_mask.is_none_or(|mask| mask & (tb::LAND_PLAYED | tb::OTHER) != 0))
}

/// Whether a card that `player` plays from `origin` satisfies this mark of a
/// play observer (rule 601.1a).
pub(super) fn played_from(
    query: RulesQuery<'_>,
    mark: &TriggerObservationCondition,
    player: PlayerId,
    origin: Option<ObjectLocation>,
) -> bool {
    if *mark == TriggerObservationCondition::CardPlayedFromExile {
        origin.is_some_and(|origin| origin.region == query.location(ZoneKind::Exile, None).region)
    } else if *mark == TriggerObservationCondition::CardPlayedOutsideHand {
        origin.is_some_and(|origin| super::cast_origin::outside_hand(query, player, origin))
    } else {
        *mark == TriggerObservationCondition::CardPlayed
    }
}

/// Whether the object is a card, so that casting it plays a card. A copy of a
/// card is not a card (CR 707.12).
pub(super) fn is_card(object: Option<&ObjectState>) -> bool {
    let Some(ObjectState {
        representation: Representation::CardLike(card),
        ..
    }) = object
    else {
        return false;
    };
    match &card.substrate {
        CardSubstrate::Components { .. } => true,
        CardSubstrate::Virtual { kind, .. } => match kind {
            VirtualObjectKind::Conjured => true,
            VirtualObjectKind::RulesCreated | VirtualObjectKind::SpellCopy => false,
        },
        CardSubstrate::Token { .. } | CardSubstrate::Opaque { .. } => false,
    }
}

/// Whether the played land is one that the text names: "a legendary land",
/// "an Island", "another land". The work is one predicate of one object.
fn land_matches(
    query: RulesQuery<'_>,
    (source, controller, ability): (&ObjectReference, PlayerId, AbilityDefId),
    filter: Option<&TargetPredicate>,
    land: Option<&ObjectReference>,
) -> Result<bool, EngineFault> {
    let Some(filter) = filter else {
        return Ok(true);
    };
    let TargetPredicate::ObjectMatching {
        domain: TargetObjectDomain::Permanent,
        predicate,
        inputs,
    } = filter
    else {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    };
    let substitutions = super::text_words::ability_substitutions(query, source, ability);
    Ok(land.is_some_and(|land| {
        super::query::bound_predicate_holds(
            query,
            controller,
            Some(source),
            land,
            (predicate, inputs),
            &substitutions,
        )
    }))
}

pub(super) fn collect(
    query: RulesQuery<'_>,
    observation: &LandPlayObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Ok(expected) = observation.before.lands_played.checked_add(1_i64.into()) else {
        return Err(EngineFault::LandCountOverflow);
    };
    if observation.after.lands_played != expected || !query.pack.watches_land_plays() {
        return Ok(());
    }
    let later = observation.before.lands_played >= crate::state::GameInt::from(1_i64);
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.battlefield_ability_sources(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for ability in super::combat_trigger_definitions::current_instances(
            query,
            *source,
            TriggerEventKind::LandPlayed,
            &current.abilities,
        )? {
            if !ability
                .active_zones
                .zones
                .contains(&AbilityZone::Battlefield)
            {
                continue;
            }
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
            let mark = trigger
                .observation_condition
                .as_ref()
                .filter(|condition| condition.marks_card_play());
            let each_play = mark.is_some();
            // The command boundary tests the programs of an intervening "if"
            // as the event happens (rule 603.4).
            if trigger.step.is_some()
                || trigger.source_tap_condition != SourceTapCondition::Any
                || trigger.intervening_condition.is_some()
                || trigger.from_zone.is_some()
                || trigger.to_zone.is_some()
                || (!each_play
                    && (trigger.observation_condition.is_some()
                        || trigger.controller_scope != TriggerControllerScope::SourceController))
                || trigger.exclude_source
                || trigger.subject != TriggerSubject::Any
                || ability.resolution_payment.is_some()
                || ability.resolution_sacrifice.is_some()
            {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            let player_watched = match trigger.controller_scope {
                TriggerControllerScope::Any => true,
                TriggerControllerScope::SourceController => controller == observation.player,
                TriggerControllerScope::OpponentOfSourceController => {
                    query.players_are_opponents(controller, observation.player)
                }
                TriggerControllerScope::ChosenPlayer
                | TriggerControllerScope::AttachedController => {
                    return Err(EngineFault::TriggerConditionProgramUnhandled);
                }
            };
            if !player_watched
                || !(each_play || later)
                || mark.is_some_and(|mark| {
                    !played_from(query, mark, observation.player, observation.from)
                })
                || !land_matches(
                    query,
                    (&ObjectReference::Live(*source), controller, ability.id),
                    trigger.object_filter.as_ref(),
                    observation.land.as_ref(),
                )?
            {
                continue;
            }
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(*source),
                controller,
                caused_by: observation.caused_by,
                // The player who played the land: "that player".
                captured: vec![TypedValue::Player(observation.player)],
            });
        }
    }
    Ok(())
}
