#![forbid(clippy::wildcard_enum_match_arm)]
//! Capture contracts for ordinary public trigger observations. This checks
//! historical input shape, not trigger matching or the resolution rules.
#[cfg(test)]
#[path = "trigger_capture_schema_attached_damage_tests.rs"]
mod attached_damage_tests;
#[path = "trigger_capture_damage_schema.rs"]
mod damage;
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityLinkRole, DefinitionCatalog, TargetPredicate, TriggerEventKind,
    TriggerSubject,
};

#[path = "trigger_capture_schema_attacks.rs"]
mod attacks;
#[path = "trigger_capture_schema_copy.rs"]
mod copy;

#[path = "trigger_capture_schema_catalog.rs"]
mod catalog_event;

/// A registered payload receives its object from the creating ability.
/// Its zone-change query follows that object, independently of the source.
pub(super) fn registered_object(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    matches!(values.first(), Some(TypedValue::Object(_)))
        && catalog_event::valid(ability, catalog, values)
}

#[path = "trigger_capture_schema_blitz.rs"]
mod blitz;
#[path = "trigger_capture_schema_created_tokens.rs"]
pub(in crate::game) mod created_tokens;
#[path = "trigger_capture_schema_creation_batch.rs"]
mod creation_batch;
#[path = "trigger_capture_schema_dash.rs"]
mod dash;
#[path = "trigger_capture_schema_flash_cleanup.rs"]
mod flash_cleanup;
#[path = "trigger_capture_schema_mobilize.rs"]
mod mobilize;
#[path = "trigger_capture_schema_myriad.rs"]
mod myriad;

#[path = "trigger_capture_schema_unearth.rs"]
mod unearth;
#[path = "trigger_capture_schema_warp.rs"]
mod warp;

#[path = "trigger_capture_schema_delayed.rs"]
pub(in crate::game) mod delayed_observer;

#[path = "trigger_capture_schema_resolved_combat.rs"]
mod resolved_combat;

#[path = "trigger_capture_schema_gift.rs"]
mod gift;
#[path = "trigger_capture_schema_mana_reflexive.rs"]
mod mana_reflexive;

#[path = "trigger_capture_schema_registered.rs"]
pub(in crate::game) mod registered;

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    // A created watcher keeps a permanent of its creator after the values of
    // its event (rule 603.7c), and its program names it by role.
    if super::schedule::created_watch_kind(ability).is_some()
        && let [
            rest @ ..,
            TypedValue::Rule(super::created_watchers::KEPT_PERMANENT),
            TypedValue::Object(_),
        ] = values
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                vizier_content_magic::event_parameter(
                    program,
                    vizier_content_magic::EventRole::Object,
                )
                .is_some()
            })
    {
        return rest.is_empty() || valid(ability, catalog, rest);
    }
    if super::finished_vote::observes(ability) {
        return ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| super::finished_vote::valid(program, values));
    }
    if vizier_content_magic::scheduled_count::producer(catalog, ability, None).is_some() {
        return super::effect_capture_layout::hand_count(values);
    }
    if let Some(schema) = super::schedule::step_links::schema(catalog, ability) {
        return schema.valid(values);
    }
    // An event body stores the values of the replaced event.
    if ability.programs.event_body.is_some() {
        return values.iter().all(|value| {
            matches!(
                value,
                TypedValue::Player(_) | TypedValue::Integer(_) | TypedValue::Object(_)
            )
        });
    }
    if ability.kind != vizier_content_magic::AbilityKind::Triggered {
        return false;
    }
    // A created watcher of a step keeps one number of its creator for its
    // body, after the active player once it fires (rule 603.7c).
    if ability.link.is_some_and(|link| {
        link.role == vizier_content_magic::CREATED_NEXT_LINK_ROLE
            || link.role == vizier_content_magic::SECOND_CREATED_NEXT_LINK_ROLE
    }) && ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.event == TriggerEventKind::StepOrPhase)
        && matches!(
            values,
            [TypedValue::Integer(_)] | [TypedValue::Player(_), TypedValue::Integer(_)]
        )
    {
        return super::schedule::reads_number(catalog, ability.id);
    }
    // The grantor follows the values of the event.
    if super::granted_grantor::names(catalog, ability) {
        let Some((TypedValue::Object(_), _event)) = values.split_last() else {
            return false;
        };
        return matches!(
            ability.trigger.as_ref().map(|trigger| trigger.event),
            Some(TriggerEventKind::AttackersDeclared | TriggerEventKind::StepOrPhase)
        );
    }
    if super::event_members::keeps(ability) {
        if ability
            .trigger
            .as_deref()
            .is_some_and(vizier_content_magic::event_members::manifest_dread)
        {
            return matches!(values, [TypedValue::Player(_), members @ ..]
                if members.len() <= 2 && super::event_members::schema(members));
        }
        return super::event_members::schema(values);
    }
    // A grouped discard stores only its count, for a program that reads it.
    if vizier_content_magic::event_members::counts_members(ability)
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                vizier_content_magic::event_parameter(
                    program,
                    vizier_content_magic::EventRole::Amount,
                )
                .is_some()
            })
    {
        return matches!(values, [TypedValue::Integer(_)]);
    }
    // A created reflexive trigger takes from its creator at most the player
    // and the object of the creator's event, then one number for each number
    // parameter.
    if ability
        .link
        .is_some_and(|link| link.role == vizier_content_magic::REFLEXIVE_LINK_ROLE)
    {
        if !super::commander_modes::valid_paid_modes(ability.mode_choice.as_deref(), values, &[]) {
            return false;
        }
        let beside = if let [TypedValue::Player(_), rest @ ..] = values {
            rest
        } else {
            values
        };
        let numbers = if let [TypedValue::Object(_), numbers @ ..] = beside {
            numbers
        } else {
            beside
        };
        return numbers.len() <= usize::from(vizier_rules::REFLEXIVE_VALUE_CAPTURES)
            && numbers
                .iter()
                .all(|value| matches!(value, TypedValue::Integer(_)))
            && ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == TriggerEventKind::Reflexive && trigger.captures.is_empty()
            });
    }
    if vizier_content_magic::regeneration_shield_rider::is_control_child(catalog, ability) {
        return matches!(values, [TypedValue::Object(_)]);
    }
    if vizier_content_magic::regeneration_shield_rider::for_child(catalog, ability).is_some() {
        return values.is_empty();
    }
    if vizier_content_magic::combat_destruction_followup::is_observer(catalog, ability) {
        return matches!(values, [TypedValue::Object(other), TypedValue::Object(combatant)] if other != combatant);
    }
    if ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(vizier_content_magic::combat_destruction_followup::is_destruction)
    {
        return registered::valid(ability, catalog, values);
    }
    if super::schedule::registered_turn::is_ability(catalog, ability.id) {
        return super::schedule::registered_turn::valid_captures(values);
    }
    if let Some((_, boundary, _)) = registered::cancellable_schedule_for(ability, catalog) {
        return matches!(values, [TypedValue::Player(_)])
            && ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == TriggerEventKind::StepOrPhase
                    && trigger.step == Some(vizier_content_magic::TriggerStep::from(boundary.step))
                    && trigger.subject == TriggerSubject::Any
                    && trigger.additional_events.is_empty()
                    && trigger.captures.is_empty()
            });
    }
    if mana_reflexive::companion(ability, catalog) {
        return values.is_empty()
            && ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.captures.is_empty());
    }
    if vizier_content_magic::created_departure::producer(catalog, ability).is_some()
        || vizier_content_magic::delayed_arrivals::producer(catalog, ability).is_some()
    {
        return super::schedule::arrivals::valid(values);
    }
    if selected_exile_return_payload(ability, catalog) {
        return values.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            && values.iter().enumerate().all(|(index, value)| {
                matches!(value, TypedValue::Object(_)) && !values[..index].contains(value)
            });
    }
    if vizier_content_magic::linked_exile_schedule::is_delayed_linked_exile_return(catalog, ability)
    {
        return matches!(values, [TypedValue::Object(_)]);
    }
    if vizier_content_magic::cipher_program::is_epic_trigger(catalog, ability) {
        return matches!(values, [TypedValue::Object(_)]);
    }
    if super::paradigm::is_ability_for_catalog(catalog, ability) {
        return matches!(values, [TypedValue::Object(_)])
            && ability.active_zones.zones == [vizier_content_magic::AbilityZone::Stack];
    }
    if super::cipher::is_trigger(catalog, ability) {
        return matches!(values, [TypedValue::Object(_)])
            && ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == TriggerEventKind::Damage
                    && trigger.subject == TriggerSubject::SourceCombatDamage
                    && trigger.object_filter == Some(TargetPredicate::Player)
                    && trigger.captures.is_empty()
            });
    }
    if super::rebound::is_ability_for_catalog(catalog, ability) {
        return matches!(values, [TypedValue::Object(_)])
            && ability.active_zones.zones == [vizier_content_magic::AbilityZone::Stack]
            && ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == TriggerEventKind::StepOrPhase
                    && trigger.step == Some(vizier_content_magic::TriggerStep::Upkeep)
                    && trigger.additional_events.is_empty()
                    && trigger.captures.is_empty()
            });
    }
    if matches!(values, [TypedValue::Rule(_)]) {
        return super::suspend::last_counter_capture_valid(ability, catalog, values);
    }
    if vizier_content_magic::next_spell_copy::is_payload(catalog, ability) {
        return vizier_content_magic::next_spell_copy::paired_producer(catalog, ability).is_some()
            && matches!(values, [TypedValue::Object(_)]);
    }
    if super::aura_return_attached::valid_capture(ability, catalog, values) {
        return true;
    }
    if flash_cleanup::valid(ability, catalog, values)
        || blitz::valid(ability, catalog, values)
        || dash::valid(ability, catalog, values)
        || mobilize::valid(ability, catalog, values)
        || creation_batch::valid(ability, catalog, values)
        || created_tokens::valid(ability, catalog, values)
        || myriad::valid(ability, catalog, values)
        || copy::valid(ability, catalog, values)
        || warp::valid(ability, catalog, values)
        || unearth::valid(ability, catalog, values)
        || catalog_event::valid(ability, catalog, values)
        || delayed_observer::valid(ability, catalog, values)
        || registered::valid(ability, catalog, values)
    {
        return true;
    }
    valid_for_event(ability, catalog, values)
}

/// The values that the events of the trigger itself supply.
fn valid_for_event(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::AttackerUnblocked
            && trigger.subject == TriggerSubject::CombatAttacker
    }) {
        return resolved_combat::valid(ability, catalog, values);
    }
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    // A static permission captures the player who used it. A registration
    // created by a resolving grant reads no player from this event.
    if trigger.event
        == TriggerEventKind::PlayerAction(vizier_content_magic::PlayerAction::UsePlayPermission)
    {
        if ability
            .link
            .is_some_and(|link| link.role == vizier_content_magic::PLAY_RIDER_LINK_ROLE)
        {
            return trigger.captures.is_empty()
                && matches!(values, [TypedValue::Player(_)])
                && super::play_grant_use::static_source(catalog, ability).is_some();
        }
        return values.is_empty() && trigger.captures.is_empty();
    }
    if ability.link.is_some()
        && !super::aura_return_attached::valid_capture(ability, catalog, values)
        && !super::champion::is_ability(catalog, ability)
        && !copy::entry_recopy(ability, catalog)
        && !printed_link_member(ability, catalog)
        && !linked_combat_pair(ability, catalog)
        && !linked_scheduled_followup(ability, catalog)
        && !granted_spell_trigger(ability, catalog)
        && super::schedule::created_watch_kind(ability).is_none()
    {
        return false;
    }
    std::iter::once(trigger.event)
        .chain(trigger.additional_events.iter().copied())
        .any(|event| matches_event(event, trigger, ability, catalog, values))
}

/// The trigger that a spell gains from an effect which waits for it (rules
/// 702.40 and 702.85). The declaring ability grants a triggered keyword, and
/// the trigger takes the captures of its own cast event.
fn granted_spell_trigger(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == vizier_content_magic::GRANTED_SPELL_LINK_ROLE)
        && ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == TriggerEventKind::SpellCast)
        && catalog
            .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
            .and_then(|id| catalog.ability(id))
            .filter(|source| {
                source.link.map(|link| link.group) == ability.link.map(|link| link.group)
            })
            .is_some_and(|source| {
                // An effect that waits resolves; a static rule is continuous.
                source
                    .programs
                    .resolution
                    .into_iter()
                    // A static rule of a permanent links its trigger too.
                    .chain(source.programs.continuous.iter().copied())
                    .filter_map(|id| catalog.program(id))
                    .any(|program| grants_spell_trigger(&program.operations))
            })
}

fn grants_spell_trigger(operations: &[vizier_rules::Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ChangeSpell { changes, .. }
                if changes.iter().any(vizier_rules::SpellChange::grants_trigger)
        ) || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(grants_spell_trigger)
    })
}

/// A trigger that is printed on its card and is part of a link. The link
/// decides what the partner can use and does not change the event, so the
/// trigger keeps the captures that [`matches_event`] states for that event.
/// A created partner takes its values from its creator instead. A reference
/// needs its partner, but no ability has to use what an exiler exiled.
fn printed_link_member(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let printed = |role| match role {
        AbilityLinkRole::Exiler | AbilityLinkRole::LinkedReference | AbilityLinkRole::Imprint => {
            true
        }
        // It observes the spell itself or the permanent that it is given
        // to, so it takes its values from that event.
        AbilityLinkRole::Custom(_) => {
            role == vizier_content_magic::MANA_SPENT_LINK_ROLE
                || role == vizier_content_magic::PLAY_RIDER_LINK_ROLE
        }
        AbilityLinkRole::Pair => false,
    };
    let resolves = |ability: &AbilityDefinition| {
        ability.mode_choice.is_some()
            || ability
                .programs
                .resolution
                .is_some_and(|id| catalog.program(id).is_some())
    };
    let Some(link) = ability.link.filter(|link| printed(link.role)) else {
        return false;
    };
    let partner = |other: &AbilityDefinition| {
        other.id != ability.id
            && other.owner == ability.owner
            && other.link.is_some_and(|other_link| {
                other_link.group == link.group && (printed(other_link.role) || resolves(other))
            })
    };
    resolves(ability)
        && (link.role != AbilityLinkRole::LinkedReference
            || catalog
                .linked_ability_pair(ability.id)
                .and_then(|id| catalog.ability(id))
                .map_or_else(|| catalog.abilities.iter().any(partner), partner))
}

/// The staged chosen-set action itself schedules the paired program after the
/// committed exile receipts. Match both closed programs and the actual linked
/// end-step occurrence, rather than treating arbitrary object-set moves as schedules.
fn selected_exile_return_payload(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    let Some(link) = ability
        .link
        .filter(|link| link.role == AbilityLinkRole::Pair)
    else {
        return false;
    };
    ability.kind == vizier_content_magic::AbilityKind::Triggered
        && trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(vizier_content_magic::TriggerStep::End)
        && trigger.subject == TriggerSubject::Any
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(&vizier_content_magic::captured_exile_set_return_to_battlefield_program())
        && catalog
            .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|source| {
                source.owner == ability.owner
                    && source.link.is_some_and(|other| other.creates(link))
                    && source
                        .programs
                        .resolution
                        .and_then(|id| catalog.program(id))
                        == Some(
                            &vizier_content_magic::selected_owned_nonland_exile_return_program(),
                        )
            })
}

fn linked_combat_pair(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    let Some(link) = ability
        .link
        .filter(|link| link.role == AbilityLinkRole::Pair)
    else {
        return false;
    };
    trigger.event == TriggerEventKind::BecomesBlocking
        && trigger.additional_events.is_empty()
        && trigger.subject == TriggerSubject::CombatBlocker
        && trigger.captures.is_empty()
        && catalog
            .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|source| {
                source.owner == ability.owner
                    && source
                        .link
                        .is_some_and(|source_link| source_link.creates(link))
                    && source
                        .programs
                        .resolution
                        .and_then(|program| catalog.program(program))
                        .is_some_and(|program| schedules_program(&program.operations))
            })
}

fn linked_scheduled_followup(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    let Some(link) = ability
        .link
        .filter(|link| link.role == AbilityLinkRole::Pair)
    else {
        return false;
    };
    trigger.event == TriggerEventKind::StepOrPhase
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && catalog
            .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|source| {
                source.owner == ability.owner
                    && source
                        .link
                        .is_some_and(|source_link| source_link.creates(link))
                    && resolves_a_schedule(source, catalog)
            })
}

/// Whether a program of `source` creates a delayed trigger. A mode of a modal
/// ability runs its own program.
fn resolves_a_schedule(source: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    source
        .programs
        .resolution
        .into_iter()
        .chain(
            source
                .mode_choice
                .iter()
                .flat_map(|choice| choice.modes.iter().map(|mode| mode.program)),
        )
        .filter_map(|program| catalog.program(program))
        .any(|program| schedules_program(&program.operations))
}

fn schedules_program(operations: &[vizier_rules::Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        vizier_rules::Operation::ApplyAction {
            kind:
                vizier_rules::ActionKind::ScheduleProgram
                | vizier_rules::ActionKind::ScheduleCancellableProgram
                | vizier_rules::ActionKind::ProgramForObjectControllerSchedule,
            ..
        } => true,
        vizier_rules::Operation::If {
            then_operations,
            else_operations,
            ..
        } => schedules_program(then_operations) || schedules_program(else_operations),
        vizier_rules::Operation::ConstInt { .. }
        | vizier_rules::Operation::ConstBool { .. }
        | vizier_rules::Operation::ConstDuration { .. }
        | vizier_rules::Operation::ConstScheduleBoundary { .. }
        | vizier_rules::Operation::ConstEntryValueDomain { .. }
        | vizier_rules::Operation::ConstVoteDomain { .. }
        | vizier_rules::Operation::ConstCapturedRule { .. }
        | vizier_rules::Operation::ConstCombatMembership { .. }
        | vizier_rules::Operation::AsObjectSet { .. }
        | vizier_rules::Operation::ConstSubtype { .. }
        | vizier_rules::Operation::LoadCapture { .. }
        | vizier_rules::Operation::Query { .. }
        | vizier_rules::Operation::ResolveRegion { .. }
        | vizier_rules::Operation::Select { .. }
        | vizier_rules::Operation::SelectMatching { .. }
        | vizier_rules::Operation::SelectEntering { .. }
        | vizier_rules::Operation::CountMoves { .. }
        | vizier_rules::Operation::AggregateObjects { .. }
        | vizier_rules::Operation::ValidateTarget { .. }
        | vizier_rules::Operation::CalculateCost { .. }
        | vizier_rules::Operation::PayCost { .. }
        | vizier_rules::Operation::ChooseOutsideCard { .. }
        | vizier_rules::Operation::Choose { .. }
        | vizier_rules::Operation::Capture { .. }
        | vizier_rules::Operation::CheckedSubtractFloorZero { .. }
        | vizier_rules::Operation::CheckedAdd { .. }
        | vizier_rules::Operation::CheckedSubtract { .. }
        | vizier_rules::Operation::CompareInt { .. }
        | vizier_rules::Operation::CheckedDivide { .. }
        | vizier_rules::Operation::CheckedNegate { .. }
        | vizier_rules::Operation::IntegerFunction { .. }
        | vizier_rules::Operation::CheckedMultiply { .. }
        | vizier_rules::Operation::AsTarget { .. }
        | vizier_rules::Operation::ProposeEvent { .. }
        | vizier_rules::Operation::ProposeEventWithResult { .. }
        | vizier_rules::Operation::ProposeZoneMoveThen { .. }
        | vizier_rules::Operation::ReplaceDamage { .. }
        | vizier_rules::Operation::NativeCall { .. }
        | vizier_rules::Operation::ApplyAction { .. }
        | vizier_rules::Operation::EmitContribution { .. }
        | vizier_rules::Operation::EmitSpellCostAdjustment { .. }
        | vizier_rules::Operation::ChangeSpell { .. }
        | vizier_rules::Operation::EmitPlayPermission { .. }
        | vizier_rules::Operation::EmitProtection { .. }
        | vizier_rules::Operation::EmitProhibition { .. }
        | vizier_rules::Operation::EmitGraveyardExile { .. }
        | vizier_rules::Operation::EmitDamageRule { .. }
        | vizier_rules::Operation::EmitRestriction { .. }
        | vizier_rules::Operation::ForEach { .. }
        | vizier_rules::Operation::Simultaneous { .. }
        | vizier_rules::Operation::Return
        | vizier_rules::Operation::Fail { .. } => false,
    })
}

/// With no captured values, players bind to the announcement controller and
/// token definitions bind in order from this pinned ability's content. Other
/// parameter types still need their ordinary historical capture contract.
fn catalog_bound_parameters(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
) -> Option<usize> {
    use vizier_rules::ValueType;
    let program = catalog.program(ability.programs.resolution?)?;
    if !program.captures.is_empty()
        || program.parameters.iter().any(|parameter| {
            !matches!(
                parameter.value_type,
                ValueType::Player | ValueType::Definition
            )
        })
        || program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == ValueType::Definition)
            .count()
            != ability.token_definitions.len()
        || ability
            .token_definitions
            .iter()
            .any(|definition| catalog.token(*definition).is_none())
    {
        return None;
    }
    Some(
        program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == ValueType::Player)
            .count(),
    )
}

fn linked_spell_player_followup(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
        .is_some_and(|source| {
            source.kind == vizier_content_magic::AbilityKind::Spell
                && matches!(
                    source.captures.as_slice(),
                    [capture] if capture.kind == vizier_rules::CaptureKind::LockedTarget
                        && capture.value_type == vizier_rules::ValueType::Target
                )
        })
}

fn linked_combat_source_followup(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
        .is_some_and(|source| {
            source.kind == vizier_content_magic::AbilityKind::Triggered
                && source.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == TriggerEventKind::AttackersDeclared
                        && trigger.additional_events == [TriggerEventKind::BecomesBlocking]
                        && trigger.subject == TriggerSubject::Source
                        && trigger.captures.is_empty()
                })
        })
}

/// The values that a move of one object supplies to its observer.
fn zone_change_values_match(
    trigger: &vizier_content_magic::TriggerDefinition,
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    use TypedValue::{Object, Player};
    if trigger.subject == TriggerSubject::SimultaneousMatching {
        // One trigger for the whole event keeps no member of it.
        trigger.captures.is_empty() && values.is_empty()
    } else if vizier_content_magic::discarded_card_exile::is_ability(catalog, ability) {
        matches!(values, [] | [Object(_)])
    } else if trigger.captures_discarding_player() || trigger.captures_discard_cause() {
        matches!(values, [Player(_)])
    } else if trigger.captures == [vizier_content_magic::TriggerCapture::BattlefieldEntryController]
    {
        trigger.subject == TriggerSubject::Any
            && trigger.from_zone.is_none()
            && trigger.to_zone == Some(vizier_content_magic::AbilityZone::Battlefield)
            && trigger.controller_scope
                == vizier_content_magic::TriggerControllerScope::OpponentOfSourceController
            && matches!(values, [Player(_)])
    } else if trigger.captures == [vizier_content_magic::TriggerCapture::BattlefieldEntryActor] {
        (vizier_content_magic::land_entry_counter_choice::ability_amount(catalog, ability)
                    .is_some()
                    || vizier_content_magic::public_object_selection::observed_actor(catalog, ability)
                        == Some(vizier_content_magic::public_object_selection::ChoiceActor::BattlefieldEntryActor))
                    && matches!(values, [Player(_)])
    } else {
        gift::zone_matches(trigger, values)
    }
}

fn matches_event(
    event: TriggerEventKind,
    trigger: &vizier_content_magic::TriggerDefinition,
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    use TypedValue::{Integer, Object, Player};
    // The one value that every requesting observer puts before its own.
    let values = if super::trigger_event_values::requests_event_player(catalog, ability, event) {
        let [Player(_), rest @ ..] = values else {
            return false;
        };
        rest
    } else {
        values
    };
    match event {
        // Its variable-length evidence is checked before the general schemas.
        TriggerEventKind::FinishVoting => false,
        TriggerEventKind::Reflexive => {
            vizier_content_magic::player_counter_payment::valid_child(ability, catalog)
                && matches!(values, [Integer(amount)] if amount.get() > 0)
        }
        // One change of one permanent also keeps how many counters it was,
        // for a body that reads it.
        TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CountersRemoved(_)
            if trigger.subject != TriggerSubject::SimultaneousMatching
                && matches!(values, [.., Integer(amount)] if amount.get() > 0) =>
        {
            matches!(values, [Integer(_)] | [Object(_), Integer(_)])
        }
        // The observer keeps the described permanent for "it".
        TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CounterRemoved(_)
            if trigger.described_subject().is_some() =>
        {
            matches!(values, [Object(_)])
        }
        TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_)
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::DayNightChanged
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited => values.is_empty(),
        // The X of the monstrosity, for an ability that reads it.
        TriggerEventKind::BecomesMonstrous => matches!(values, [] | [Integer(_)]),
        // The revealed card, which the reveal shows while the ability waits, or
        // the permanent that a player turned face up.
        TriggerEventKind::PlayerAction(
            vizier_content_magic::PlayerAction::RevealFirstDraw
            | vizier_content_magic::PlayerAction::TurnFaceUp,
        ) => {
            matches!(values, [Object(_)])
        }
        TriggerEventKind::PlayerAction(vizier_content_magic::PlayerAction::Clash) => {
            values.is_empty()
                || matches!(values, [Integer(amount)] if (0..=1).contains(&amount.get()))
        }
        TriggerEventKind::PlayerAction(action) => {
            values.is_empty() || action.has_amount() && matches!(values, [Integer(_)])
        }
        TriggerEventKind::DrawCard => {
            (trigger.captures.is_empty() && values.is_empty())
                || (trigger.captures == [vizier_content_magic::TriggerCapture::DrawingPlayer]
                    && matches!(values, [Player(_)]))
        }
        TriggerEventKind::ZoneChange => zone_change_values_match(trigger, ability, catalog, values),
        TriggerEventKind::StateTrigger => {
            if vizier_content_magic::captured_set_sacrifice::is_ability(catalog, ability) {
                !values.is_empty()
                    && values.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                    && values.iter().enumerate().all(|(index, value)| {
                        matches!(value, Object(_)) && !values[..index].contains(value)
                    })
            } else {
                matches!(values, [Object(_)])
            }
        }
        // A player is no object: only a program that reads the spell or
        // ability stores one.
        TriggerEventKind::BecomesTarget if trigger.subject == TriggerSubject::TargetedPlayer => {
            if trigger.captures.is_empty() {
                values.is_empty()
            } else {
                matches!(values, [Object(_)])
            }
        }
        TriggerEventKind::CombatBlock if trigger.subject.observes_block_pairs() => {
            attacks::matches(event, trigger, ability, catalog, values)
        }
        TriggerEventKind::MiracleRevealed
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::CreatureBlocks => {
            if trigger.captures == [vizier_content_magic::TriggerCapture::BlockPairMembers] {
                matches!(values, [Object(_), Object(_), Object(_)])
            } else {
                matches!(values, [Object(_)])
            }
        }
        TriggerEventKind::SpellCast => spell_cast_values_match(trigger, values),
        TriggerEventKind::AbilityActivated => {
            // A mana trigger resolves immediately and has no stack or
            // queue entry (605.4a). A stack trigger keeps every declared
            // input, even after the activated permanent has left.
            if ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::ManaAbility)
            {
                return false;
            }
            if trigger.captures.as_slice()
                == [vizier_content_magic::TriggerCapture::ActivatedObject]
                || trigger.captures.as_slice()
                    == [vizier_content_magic::TriggerCapture::ActivatedStackAbility]
            {
                matches!(values, [Player(_), Object(_)])
            } else {
                matches!(values, [Player(_)])
            }
        }
        TriggerEventKind::LandPlayed => matches!(values, [Player(_)]),
        TriggerEventKind::ObjectAct(_) => {
            if takes_parameter(ability, catalog, vizier_rules::ValueType::Object) {
                matches!(values, [Object(_)])
            } else {
                values.is_empty()
            }
        }
        TriggerEventKind::EnlistedAsAttacker => {
            vizier_content_magic::is_enlist_keyword(catalog, ability)
                && matches!(values, [Object(_)])
        }
        TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::AttackersDeclared
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked => {
            attacks::matches(event, trigger, ability, catalog, values)
        }
        TriggerEventKind::LifeGain => {
            (trigger.captures.is_empty() && values.is_empty())
                || (trigger.captures == [vizier_content_magic::TriggerCapture::LifeGained]
                    && matches!(values, [Integer(amount)] if amount.get() > 0))
        }
        TriggerEventKind::LifeChange => match trigger.captures.as_slice() {
            // No instruction reads the amount.
            [] => values.is_empty(),
            [vizier_content_magic::TriggerCapture::LifeLost] => {
                matches!(values, [Integer(amount)] if amount.get() > 0)
            }
            _ => false,
        },
        TriggerEventKind::StepOrPhase => {
            if linked_scheduled_followup(ability, catalog) {
                if catalog
                    .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
                    .and_then(|id| catalog.ability(id))
                    .and_then(|source| source.programs.resolution)
                    .and_then(|id| catalog.program(id))
                    .and_then(|program| {
                        super::effect_capture_layout::scheduled_public_capture_boundary(
                            program, values,
                        )
                    })
                    .is_some_and(|boundary| {
                        trigger.step == Some(vizier_content_magic::TriggerStep::from(boundary.step))
                    })
                {
                    return true;
                }
                let public_power = catalog
                    .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
                    .and_then(|id| catalog.ability(id))
                    .and_then(|source| source.programs.resolution)
                    .and_then(|program| {
                        let boundary = catalog
                            .program(program)
                            .and_then(vizier_content_magic::scheduled_target_power_boundary)?;
                        Some((program, super::schedule::schedule_event_kind(boundary)))
                    });
                if let Some((program, kind)) = public_power {
                    return matches!(values,
                        [Object(_), Integer(power), Integer(zero)]
                            if power.get() >= 0 && zero.get() == 0)
                        && super::effect_capture_layout::delayed_trigger_captures_disclosable(
                            catalog, program, kind, values,
                        );
                }
                let player_parameters = catalog_bound_parameters(ability, catalog);
                if player_parameters == Some(1) && linked_spell_player_followup(ability, catalog) {
                    return matches!(values, [Player(_)]);
                }
                let source_combat_parameters = ability
                    .programs
                    .resolution
                    .and_then(|program| catalog.program(program))
                    .is_some_and(|program| {
                        program.captures.is_empty()
                            && matches!(
                                program.parameters.as_slice(),
                                [target, player]
                                    if target.value_type == vizier_rules::ValueType::Target
                                        && player.value_type == vizier_rules::ValueType::Player
                            )
                    });
                // The payload binds its source, or takes the one object
                // that its creator captured.
                if source_combat_parameters && linked_combat_source_followup(ability, catalog) {
                    return matches!(values, [] | [Object(_)]);
                }
                if player_parameters.is_some() {
                    return values.is_empty();
                }
                return matches!(values, [Object(_)]);
            }
            if trigger.captures.as_slice()
                == [vizier_content_magic::TriggerCapture::DamagedBySourceThisTurnDied]
            {
                return values.is_empty()
                    && vizier_content_magic::damage_history_return::linked_sacrifice(
                        catalog, ability.id,
                    )
                    .is_some();
            }
            if trigger.captures == [vizier_content_magic::TriggerCapture::StepAttachedObject] {
                return trigger.subject == TriggerSubject::AttachedObject
                    && trigger.step.is_some()
                    && matches!(values, [Player(_), Object(_)]);
            }
            let [Player(_), captured @ ..] = values else {
                return false;
            };
            let counts = if captures_attached_object(trigger, ability, catalog) {
                let Some((Object(_), counts)) = captured.split_last() else {
                    return false;
                };
                counts
            } else {
                captured
            };
            counts.len() == trigger.captures.len()
                && counts
                    .iter()
                    .zip(&trigger.captures)
                    .all(|(value, capture)| match capture {
                        vizier_content_magic::TriggerCapture::ActivePlayerUntappedLandsAtTurnStart => {
                            matches!(value, Integer(count) if count.get() >= 0)
                        }
                        vizier_content_magic::TriggerCapture::DamagedBySourceThisTurnDied
                        | vizier_content_magic::TriggerCapture::PaidCounterAmount
                        | vizier_content_magic::TriggerCapture::LifeLost
                        | vizier_content_magic::TriggerCapture::LifeGained
                        | vizier_content_magic::TriggerCapture::DefendingPlayer
                        | vizier_content_magic::TriggerCapture::EnlistedCreature
                        | vizier_content_magic::TriggerCapture::ActivatedStackAbility
                        | vizier_content_magic::TriggerCapture::ActivatedObject
                        | vizier_content_magic::TriggerCapture::SourceZoneChangeSuccessor
                        | vizier_content_magic::TriggerCapture::ZoneChangeSuccessor
                        | vizier_content_magic::TriggerCapture::ZoneChangePredecessor
                        | vizier_content_magic::TriggerCapture::GiftRecipient
                        | vizier_content_magic::TriggerCapture::ExploitedBySource
                        | vizier_content_magic::TriggerCapture::ConspirePaid
                        | vizier_content_magic::TriggerCapture::ReplicatePayments(_)
                        | vizier_content_magic::TriggerCapture::SquadPayments(_)
                        | vizier_content_magic::TriggerCapture::TimesKicked
                        | vizier_content_magic::TriggerCapture::SourceCastFromHand
                        | vizier_content_magic::TriggerCapture::DamageRecipientObject
                        | vizier_content_magic::TriggerCapture::StepAttachedObject
                        | vizier_content_magic::TriggerCapture::BattlefieldEntryActor
                        | vizier_content_magic::TriggerCapture::DrawingPlayer
                        | vizier_content_magic::TriggerCapture::BattlefieldEntryController
        | vizier_content_magic::TriggerCapture::DiscardCauseController
        | vizier_content_magic::TriggerCapture::DiscardingPlayer
                        | vizier_content_magic::TriggerCapture::SpellCaster
                        | vizier_content_magic::TriggerCapture::PriorSpellsCastThisTurn
                    | vizier_content_magic::TriggerCapture::PriorQualifiedCasts(_)
                        | vizier_content_magic::TriggerCapture::SpellManaSpent
                        | vizier_content_magic::TriggerCapture::SpellColorsSpent
                        | vizier_content_magic::TriggerCapture::SpellColoredManaSpent
                        | vizier_content_magic::TriggerCapture::AttackingPlayer
                        | vizier_content_magic::TriggerCapture::EventMembers
                        | vizier_content_magic::TriggerCapture::BlockPairMembers => false,
                    })
        }
        // The printed words of a permanent keep no value of the event.
        TriggerEventKind::ControllerChanged => {
            trigger.from_zone == Some(vizier_content_magic::AbilityZone::Battlefield)
                && matches!(
                    trigger.subject,
                    TriggerSubject::Source | TriggerSubject::Any
                )
                && values.is_empty()
        }
        TriggerEventKind::BecomesUntapped if trigger.subject == TriggerSubject::Source => {
            trigger.subject == TriggerSubject::Source
                && trigger.controller_scope
                    == vizier_content_magic::TriggerControllerScope::SourceController
                && trigger.object_filter.is_none()
                && matches!(values, [Player(_)])
        }
        TriggerEventKind::PermanentTapped | TriggerEventKind::BecomesUntapped => {
            let captures_object =
                matches!(
                    trigger.subject,
                    TriggerSubject::Any
                        | TriggerSubject::AttachedObject
                        | TriggerSubject::DamageRecipientAttachedObject
                ) && takes_parameter(ability, catalog, vizier_rules::ValueType::Object);
            if captures_object {
                matches!(values, [Player(_), Object(_)])
            } else {
                matches!(values, [Player(_)])
            }
        }
        TriggerEventKind::Damage => damage::valid(
            trigger,
            values,
            super::damage_triggers::captures_event_amount(catalog, ability),
            if matches!(
                trigger.subject,
                TriggerSubject::ControlledCreatureCombatDamage
                    | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
            ) {
                captures_combat_dealer(ability, catalog)
            } else if matches!(trigger.subject, TriggerSubject::MatchingDamage(_)) {
                super::damage_triggers::watched_object(catalog, ability).is_some()
            } else {
                first_parameter_is(ability, catalog, vizier_rules::ValueType::Object)
            },
        ),
    }
}

pub(super) fn captures_attached_object(
    trigger: &vizier_content_magic::TriggerDefinition,
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
) -> bool {
    matches!(
        trigger.subject,
        TriggerSubject::AttachedObject | TriggerSubject::DamageRecipientAttachedObject
    ) && ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            program
                .parameters
                .iter()
                .any(|parameter| parameter.value_type == vizier_rules::ValueType::Object)
                || vizier_content_magic::artifact_name_group_program::minimum(program).is_some()
        })
}

/// A guarded effect on the dealer takes the observed object and
/// optionally the hit amount. Explicit ability sources have a separate capture.
pub(super) fn captures_combat_dealer(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
) -> bool {
    use vizier_rules::ValueType;
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    // A program with event roles names the dealer as the object of the hit,
    // and so can the intervening "if" (rule 603.4).
    let condition = ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.condition_program)
        .and_then(|id| catalog.program(id));
    if std::iter::once(program).chain(condition).any(|program| {
        vizier_content_magic::event_parameter(program, vizier_content_magic::EventRole::Object)
            .is_some()
    }) {
        return true;
    }
    let [dealer, rest @ ..] = program.parameters.as_slice() else {
        return false;
    };
    program.captures.is_empty()
        && dealer.value_type == ValueType::Object
        && (rest.is_empty() || matches!(rest, [amount] if amount.value_type == ValueType::Int))
}

/// The resolution's subject operand, which attached damage collection fills
/// with either the observed object or a player.
fn first_parameter_is(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    value_type: vizier_rules::ValueType,
) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(|program| program.parameters.first())
        .is_some_and(|parameter| parameter.value_type == value_type)
}

fn takes_parameter(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    value_type: vizier_rules::ValueType,
) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            program
                .parameters
                .iter()
                .any(|parameter| parameter.value_type == value_type)
        })
}

#[cfg(test)]
#[path = "trigger_capture_schema_tests.rs"]
mod tests;

fn spell_cast_values_match(
    trigger: &vizier_content_magic::TriggerDefinition,
    values: &[TypedValue],
) -> bool {
    use TypedValue::{Integer, Object, Player};
    if trigger.captures == [vizier_content_magic::TriggerCapture::SpellCaster] {
        return matches!(values, [Player(_)]);
    }
    if trigger.captures == [vizier_content_magic::TriggerCapture::ConspirePaid] {
        return matches!(values, [Object(_), Integer(n)] if n.get() == 1);
    }
    if trigger.captures == [vizier_content_magic::TriggerCapture::PriorSpellsCastThisTurn]
        || matches!(trigger.captures.as_slice(), [capture] if capture.is_spell_payment())
        || matches!(
            trigger.captures.as_slice(),
            [vizier_content_magic::TriggerCapture::ReplicatePayments(_)
                | vizier_content_magic::TriggerCapture::PriorQualifiedCasts(_)]
        )
    {
        matches!(values, [Object(_), Integer(n)] if n.get() >= 0)
    } else {
        matches!(values, [Object(_)])
    }
}

#[cfg(test)]
#[path = "trigger_capture_schema_opus_tests.rs"]
pub(in crate::game) mod opus_tests;

#[cfg(test)]
mod selected_exile_return_tests {
    use super::*;
    use crate::state::{ObjectReference, TypedValue};
    use vizier_core::ObjectId;

    #[test]
    fn linked_selected_exile_source_and_delayed_capture_are_exact() {
        let source = crate::game::test_support::supported_source()
            .lines()
            .find(|line| line.contains("\"e15504a7-2b67-4185-b916-172145f10b19\""))
            .expect("published Yorion source");
        let pack = crate::game::test_support::oracle_fixture_pack(source);
        let catalog = pack.catalog();
        let payloads = catalog
            .abilities
            .iter()
            .filter(|ability| selected_exile_return_payload(ability, catalog))
            .collect::<Vec<_>>();
        assert_eq!(payloads.len(), 1);
        let payload = payloads[0];
        let source = catalog
            .linked_ability_with_role(payload.id, AbilityLinkRole::LinkedReference)
            .and_then(|id| catalog.ability(id))
            .unwrap();
        assert!(printed_link_member(source, catalog));
        let value = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(1, 1)));
        assert!(valid(source, catalog, std::slice::from_ref(&value)));
        assert!(valid(payload, catalog, &[]));
        assert!(valid(payload, catalog, std::slice::from_ref(&value)));
        assert!(!valid(payload, catalog, &[value.clone(), value]));
        let mut malformed = payload.clone();
        malformed.programs.resolution = None;
        assert!(!selected_exile_return_payload(&malformed, catalog));
        malformed = payload.clone();
        malformed.trigger.as_mut().unwrap().step = Some(vizier_content_magic::TriggerStep::Upkeep);
        assert!(!selected_exile_return_payload(&malformed, catalog));
    }
}
