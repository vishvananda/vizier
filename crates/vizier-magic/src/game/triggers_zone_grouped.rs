//! "Whenever one or more ...": a zone change batch is one simultaneous event,
//! so an ability triggers at most once for it (rule 603.2c). Each observer
//! makes one pass over the members of the event, and no pass pairs them.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{
    AbilityDefinition, AbilityZone, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_core::EventSeq;

use super::super::ObservedTrigger;
use super::super::departure_limits::instances::Before;
use super::super::observation::{self, ObservedZoneChange, TriggerSource};
use crate::game::EngineFault;
use crate::game::query::RulesQuery;
use crate::game::trigger_once_each_turn;
use crate::game::trigger_rule::Rules;
use crate::state::{GameInt, MagicEventKind, ObjectReference, TypedValue};

pub(in crate::game::triggers) fn observes(ability: &AbilityDefinition) -> bool {
    ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.subject == TriggerSubject::SimultaneousMatching)
}

/// The card that a member of a card event is. A card that leaves a graveyard is
/// read as it last existed there (rule 603.10a). A card that is put into one, or
/// into exile, is read as it arrived: that ability is not a
/// leaves-the-battlefield ability (rule 603.6c). A card in a hand or library is
/// hidden, so only the facts that its last existence shows are read. A move
/// inside one zone does not put a card there.
pub(in crate::game::triggers) fn graveyard_card(
    trigger: &TriggerDefinition,
    change: &ObservedZoneChange,
) -> Option<ObjectReference> {
    if trigger.from_zone.is_none() && change.from == change.to {
        return None;
    }
    if trigger.from_zone == Some(AbilityZone::Graveyard) || arrives_hidden(trigger) {
        change.old_lki.map(ObjectReference::LastKnown)
    } else {
        change.successor.map(ObjectReference::Live)
    }
}

/// Whether the trigger observes discards (rule 701.9a).
pub(in crate::game::triggers) fn observes_discards(trigger: &TriggerDefinition) -> bool {
    trigger.from_zone == Some(AbilityZone::Hand)
        && trigger.zone_change_reason == ZoneChangeReasonFilter::Discard
}

/// The discarded card as it is where it arrived. A card that went to a hidden
/// zone has no characteristics for a filter to read (rule 701.9c).
pub(in crate::game::triggers) fn discarded_card(
    change: &ObservedZoneChange,
) -> Option<ObjectReference> {
    match change.to {
        Some(
            AbilityZone::Battlefield
            | AbilityZone::Graveyard
            | AbilityZone::Stack
            | AbilityZone::Exile,
        ) => change.successor.map(ObjectReference::Live),
        Some(
            AbilityZone::Any
            | AbilityZone::Library
            | AbilityZone::Hand
            | AbilityZone::Command
            | AbilityZone::Ante
            | AbilityZone::Sideboard,
        )
        | None => None,
    }
}

/// One-use death observers are collected apart, from the state before the
/// event.
pub(super) fn collect(
    query: RulesQuery<'_>,
    (rules, before): (&Rules, &Before),
    sources: &[TriggerSource],
    changes: &[ObservedZoneChange],
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    designations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    for source in sources {
        let mut counted = BTreeSet::new();
        // The definitions of one printed line are the origins of one group, so
        // one batch triggers the line once.
        let mut lines = Vec::new();
        for ability in source
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
        {
            let Some(trigger) = ability.trigger.as_ref() else {
                continue;
            };
            if !observes(ability)
                || !trigger.observes(TriggerEventKind::ZoneChange)
                || trigger_once_each_turn::observes_departure(ability)
                || (looks_back(trigger) && arrived(source, changes))
            {
                continue;
            }
            // Whether a member triggers it. A rule about triggers reads each
            // member; otherwise the first is enough. A condition that asks
            // any member belongs to an ability that keeps all of them.
            let mut held = false;
            let mut causes = Vec::new();
            let keeps = crate::game::event_members::keeps(ability);
            let mut members = Vec::new();
            // "Whenever a player discards one or more cards" triggers once
            // for each player of the event.
            // "A player mills one or more cards" does the same; "one or more
            // cards are milled" does not.
            let by_player = observes_discards(trigger)
                || trigger.zone_change_reason == ZoneChangeReasonFilter::MillByEachPlayer;
            let mut players = BTreeSet::new();
            let counts = crate::game::event_members::counts(query, ability);
            let mut discarded = BTreeMap::new();
            for change in changes {
                if observation::trigger_matches(query, source, ability, change)? {
                    held |=
                        observation::holds_for_member(query, source.controller, trigger, change);
                    if by_player {
                        players.extend(change.controller);
                    }
                    if counts {
                        *discarded.entry(change.controller).or_insert(0_i64) += 1;
                    }
                    if keeps && let Some(reference) = kept_member(trigger, change) {
                        members.push((change.controller, reference));
                    }
                    if !rules.is_empty() {
                        causes.push(super::rule_cause(change));
                    } else if !by_player && !keeps && !counts {
                        break;
                    }
                }
            }
            let line = (ability.owner, ability.ordinal);
            if !held || lines.contains(&line) {
                continue;
            }
            lines.push(line);
            let instances = rules.instances(query, &source.reference, ability, &causes);
            if instances == 0 {
                continue;
            }
            let granted = match before.instances(query, source, ability)? {
                Some(granted) if counted.insert(ability.id) => granted,
                Some(_) => continue,
                None => 1,
            };
            if granted == 0
                || !trigger_once_each_turn::event_holds(
                    query,
                    &source.reference,
                    source.controller,
                    ability,
                )?
            {
                continue;
            }
            let count = match source.reference {
                // The queue admits it when the group is complete.
                ObjectReference::Live(_)
                    if trigger_once_each_turn::admits_group_when_queued(ability) =>
                {
                    1
                }
                ObjectReference::Live(object) => {
                    trigger_once_each_turn::admit(query, object, ability, designations)?
                }
                ObjectReference::LastKnown(departed) => usize::from(
                    !trigger_once_each_turn::spent_before_departure(query, departed, ability),
                ),
            };
            // One trigger for each player of the event, when the ability
            // says so; each keeps the members of its player.
            let groups = if by_player && !trigger_once_each_turn::uses_limit(ability) {
                if (keeps || counts) && !players.is_empty() {
                    players.iter().copied().map(Some).collect()
                } else {
                    vec![None; players.len().max(1)]
                }
            } else {
                vec![None]
            };
            for player in groups {
                let captured = if counts {
                    let many = discarded
                        .iter()
                        .filter(|(member, _)| player.is_none() || **member == player)
                        .map(|(_, many)| *many)
                        .sum();
                    vec![TypedValue::Integer(GameInt::new(many))]
                } else {
                    crate::game::event_members::capture(
                        members
                            .iter()
                            .filter(|(member, _)| player.is_none() || *member == player)
                            .map(|(_, reference)| reference.clone()),
                    )?
                };
                output.extend(std::iter::repeat_n(
                    ObservedTrigger {
                        address: source.address,
                        ability: ability.clone(),
                        source: source.reference.clone(),
                        controller: source.controller,
                        caused_by,
                        captured,
                    },
                    count * instances * granted,
                ));
            }
        }
    }
    Ok(())
}

/// The object that a member of the event is for a reader of the members: a
/// discarded card where it arrived, a permanent that entered or left the
/// battlefield, or a card of the graveyard or exile.
fn kept_member(
    trigger: &TriggerDefinition,
    change: &ObservedZoneChange,
) -> Option<ObjectReference> {
    if observes_discards(trigger) {
        discarded_card(change)
    } else if trigger.from_zone == Some(AbilityZone::Battlefield)
        || trigger.to_zone == Some(AbilityZone::Battlefield)
    {
        observation::observed_permanent(change)
    } else {
        graveyard_card(trigger, change)
    }
}

/// Leaving the battlefield or a graveyard, and arriving in a hand or library,
/// look back (rule 603.10a). Entering the battlefield does not (rule 603.6a).
fn looks_back(trigger: &TriggerDefinition) -> bool {
    trigger.to_zone != Some(AbilityZone::Battlefield)
        && (trigger.from_zone == Some(AbilityZone::Battlefield)
            || trigger.from_zone == Some(AbilityZone::Graveyard)
            || arrives_hidden(trigger))
}

/// "Is put into a library from anywhere": the object goes where only its
/// owner is known.
pub(in crate::game::triggers) fn arrives_hidden(trigger: &TriggerDefinition) -> bool {
    trigger.from_zone.is_none()
        && matches!(
            trigger.to_zone,
            Some(AbilityZone::Hand | AbilityZone::Library)
        )
}

/// A permanent that the event itself made did not exist before it, so it has no
/// ability that looks back at the event.
fn arrived(source: &TriggerSource, changes: &[ObservedZoneChange]) -> bool {
    matches!(source.reference, ObjectReference::Live(object) if changes
        .iter()
        .any(|change| change.successor == Some(object) && change.old_object != object))
}
