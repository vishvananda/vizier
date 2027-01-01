//! The members of a grouped event that a trigger keeps. "Whenever one or more"
//! triggers once for the whole event (rule 603.2c). "Those creatures", "them"
//! and "that many" then name the members of that event, and the trigger
//! stores each one as an object.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DamageRecorded, DamageWatch, DamageWatchGrouping,
    DefinitionCatalog, TriggerCapture, TriggerConditionDefinition, TriggerDefinition,
    TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};

/// Whether the trigger stores the members of its event.
#[must_use]
pub fn keeps(trigger: &TriggerDefinition) -> bool {
    trigger.captures == [TriggerCapture::EventMembers]
}

/// Whether the trigger stands for every matching zone change of one event, so
/// that "that many" counts them (rule 603.2c). A discarded card that a hidden
/// zone took counts too (rules 701.9a and 701.9c). A limited observer of
/// departures is collected apart and has no count.
#[must_use]
pub fn counts_members(ability: &AbilityDefinition) -> bool {
    !crate::observes_departure(ability)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.subject == TriggerSubject::SimultaneousMatching
                && trigger.additional_events.is_empty()
                && trigger.captures.is_empty()
        })
}

/// Whether a member can be a card that only its owner knows: one that the
/// event puts into a hand or a library from a zone that does not show it.
/// Whether one observation of the watch can have several sources of damage,
/// which are then its members (rules 120.2 and 603.2c).
#[must_use]
pub fn groups_dealers(watch: DamageWatch) -> bool {
    watch.recorded == DamageRecorded::Nothing
        && matches!(
            watch.grouping,
            DamageWatchGrouping::EachRecipient
                | DamageWatchGrouping::Batch
                | DamageWatchGrouping::BatchPlayers
        )
}

#[must_use]
pub fn hides_members(from: Option<AbilityZone>, to: Option<AbilityZone>) -> bool {
    matches!(to, Some(AbilityZone::Hand | AbilityZone::Library))
        && !matches!(
            from,
            Some(AbilityZone::Battlefield | AbilityZone::Graveyard)
        )
}

/// "Whenever you cast a spell that targets one or more creatures": the
/// members are the permanents of these types that the spell targets.
fn targeted_by_spell(trigger: &TriggerDefinition) -> bool {
    trigger.event == TriggerEventKind::SpellCast
        && trigger.additional_events.is_empty()
        && matches!(
            trigger.observation_condition,
            Some(TriggerObservationCondition::SpellTargetsPermanentTypes(_))
        )
}

/// A single player's manifest dread action carries its graveyard arrivals,
/// including the empty group when no card reached that graveyard (701.62).
#[must_use]
pub fn manifest_dread(trigger: &TriggerDefinition) -> bool {
    trigger.event == TriggerEventKind::PlayerAction(crate::PlayerAction::ManifestDread)
        && trigger.subject == TriggerSubject::Any
        && trigger.additional_events.is_empty()
        && trigger.object_filter.is_none()
        && keeps(trigger)
}

/// The one input that reads the members is the set input of the program.
pub(crate) fn valid_capture(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> bool {
    keeps(trigger)
        && ability.kind == AbilityKind::Triggered
        && (trigger.subject == TriggerSubject::SimultaneousMatching
            || matches!(trigger.subject, TriggerSubject::MatchingDamage(watch) if groups_dealers(watch))
            || targeted_by_spell(trigger)
            || manifest_dread(trigger))
        // The observer of an entry tests this fact. The origin of an arrival
        // is a condition of the group, so the stored list is all members.
        && matches!(
            trigger.intervening_condition,
            None | Some(TriggerConditionDefinition::CastFact(_))
        )
        // A condition of the event alone is tested before the members are
        // stored, and it reads none of them.
        && trigger.condition_program.is_none_or(|id| {
            catalog.program(id).is_some_and(|program| {
                program.kind == ProgramKind::TriggerEventCondition
                    && !crate::reads_event_values(program)
            })
        })
        && !hides_members(trigger.from_zone, trigger.to_zone)
        && ability.mode_choice.is_none()
        && ability.resolution_payment.is_none()
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program.kind == ProgramKind::TriggerResolution
                    && program
                        .parameters
                        .iter()
                        .filter(|parameter| parameter.value_type == ValueType::ObjectSet)
                        .count()
                        == 1
            })
}
