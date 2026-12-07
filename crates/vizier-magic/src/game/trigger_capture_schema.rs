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

#[path = "trigger_capture_schema_blitz.rs"]
mod blitz;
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
    if ability.kind != vizier_content_magic::AbilityKind::Triggered {
        return false;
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
    if vizier_content_magic::scheduled_next_spell_capture_free(catalog, ability) {
        return values.is_empty();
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
        || myriad::valid(ability, catalog, values)
        || copy::valid(ability, catalog, values)
        || warp::valid(ability, catalog, values)
        || unearth::valid(ability, catalog, values)
        || catalog_event::valid(ability, catalog, values)
        || delayed_observer::valid(ability, catalog, values)
        || registered::valid(ability, catalog, values)
        || (matches!(values, [TypedValue::Object(_)])
            && super::resolution_evaluation::called_coins::source_counter_series(ability, catalog))
    {
        return true;
    }
    if ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::AttackerUnblocked
            && trigger.subject == TriggerSubject::CombatAttacker
    }) {
        return resolved_combat::valid(ability, catalog, values);
    }
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    if ability.link.is_some()
        && !super::aura_return_attached::valid_capture(ability, catalog, values)
        && !super::champion::is_ability(catalog, ability)
        && !copy::entry_recopy(ability, catalog)
        && !linked_combat_schedule(ability, catalog)
        && !linked_damage_schedule(ability, catalog)
        && !linked_combat_pair(ability, catalog)
        && !linked_schedule_source(ability, catalog)
        && !linked_observer_source(ability, catalog)
        && !linked_hideaway_source(ability, catalog)
        && !linked_scheduled_followup(ability, catalog)
    {
        return false;
    }
    std::iter::once(trigger.event)
        .chain(trigger.additional_events.iter().copied())
        .any(|event| matches_event(event, trigger, ability, catalog, values))
}

/// These source observations are captured before their resolution executes.
/// A linked resolution does not replace the native observer's public inputs.
fn linked_observer_source(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    use vizier_content_magic::{AbilityZone, TriggerCapture};
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    let ordinary = match trigger.event {
        TriggerEventKind::AttackersDeclared
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::TurnsFaceUp => {
            trigger.subject == TriggerSubject::Source && trigger.captures.is_empty()
        }
        TriggerEventKind::StepOrPhase => {
            trigger.step.is_some()
                && matches!(
                    trigger.subject,
                    TriggerSubject::Source | TriggerSubject::Any
                )
                && (trigger.captures.is_empty()
                    || trigger.captures == [TriggerCapture::DamagedBySourceThisTurnDied])
        }
        TriggerEventKind::ZoneChange => {
            matches!(
                trigger.subject,
                TriggerSubject::DamagedBySourceThisTurn
                    | TriggerSubject::DamagedByAttachedSourceThisTurn
            ) && trigger.from_zone == Some(AbilityZone::Battlefield)
                && trigger.to_zone == Some(AbilityZone::Graveyard)
                && trigger.captures.is_empty()
        }
        TriggerEventKind::Reflexive
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::DayNightChanged
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::SpellCast
        | TriggerEventKind::AbilityActivated
        | TriggerEventKind::Damage
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::PermanentTapped
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::LifeChange
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::DrawCard
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::LifeGain
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::DungeonRoomEntered(_) => false,
    };
    ordinary
        && ability.kind == vizier_content_magic::AbilityKind::Triggered
        && trigger.additional_events.is_empty()
        && ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| program.kind == vizier_rules::ProgramKind::TriggerResolution)
        && catalog
            .linked_ability_pair(ability.id)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|followup| {
                followup.owner == ability.owner
                    && followup
                        .link
                        .zip(ability.link)
                        .is_some_and(|(pair, source)| {
                            pair.role == AbilityLinkRole::Pair && pair.group == source.group
                        })
                    && followup
                        .programs
                        .resolution
                        .and_then(|id| catalog.program(id))
                        .is_some()
            })
}

fn linked_schedule_source(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.additional_events.is_empty()
                && trigger.subject == TriggerSubject::Source
                && trigger.captures.is_empty()
        })
        && catalog
            .linked_ability_pair(ability.id)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|followup| {
                followup.kind == vizier_content_magic::AbilityKind::Triggered
                    && followup.owner == ability.owner
                    && followup
                        .link
                        .zip(ability.link)
                        .is_some_and(|(followup, source)| followup.group == source.group)
                    && (linked_scheduled_followup(followup, catalog)
                        || selected_exile_return_payload(followup, catalog))
            })
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                schedules_program(&program.operations)
                    || *program
                        == vizier_content_magic::selected_owned_nonland_exile_return_program()
            })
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
                    && source.link.is_some_and(|other| other.group == link.group)
                    && source
                        .programs
                        .resolution
                        .and_then(|id| catalog.program(id))
                        == Some(
                            &vizier_content_magic::selected_owned_nonland_exile_return_program(),
                        )
            })
}

fn linked_damage_schedule(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::Damage
                && trigger.additional_events.is_empty()
                && matches!(
                    trigger.subject,
                    TriggerSubject::Source | TriggerSubject::SourceCombatDamage
                )
                && trigger.captures.is_empty()
                && matches!(
                    trigger.object_filter,
                    Some(
                        TargetPredicate::Player
                            | TargetPredicate::OpponentPlayer
                            | TargetPredicate::PlayerOrPlaneswalker
                    )
                )
        })
        && catalog
            .linked_ability_pair(ability.id)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|followup| {
                followup.owner == ability.owner
                    && followup
                        .link
                        .zip(ability.link)
                        .is_some_and(|(followup, source)| followup.group == source.group)
                    && linked_scheduled_followup(followup, catalog)
            })
        && ability
            .programs
            .resolution
            .and_then(|program| catalog.program(program))
            .is_some_and(|program| schedules_program(&program.operations))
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
                    && source.link.is_some_and(|source_link| {
                        source_link.group == link.group
                            && source_link.role == AbilityLinkRole::LinkedReference
                    })
                    && source
                        .programs
                        .resolution
                        .and_then(|program| catalog.program(program))
                        .is_some_and(|program| schedules_program(&program.operations))
            })
}

fn linked_combat_schedule(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    ability
        .link
        .as_ref()
        .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            (trigger.event == TriggerEventKind::CombatBlock && trigger.additional_events.is_empty())
                || (trigger.event == TriggerEventKind::AttackersDeclared
                    && trigger.additional_events == [TriggerEventKind::BecomesBlocking]
                    && trigger.subject == TriggerSubject::Source
                    && trigger.captures.is_empty())
        })
        && ability
            .programs
            .resolution
            .and_then(|program| catalog.program(program))
            .is_some_and(|program| schedules_program(&program.operations))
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
                        .is_some_and(|source_link| source_link.group == link.group)
                    && source
                        .programs
                        .resolution
                        .and_then(|program| catalog.program(program))
                        .is_some_and(|program| schedules_program(&program.operations))
            })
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
        | vizier_rules::Operation::ValidateTarget { .. }
        | vizier_rules::Operation::CalculateCost { .. }
        | vizier_rules::Operation::PayCost { .. }
        | vizier_rules::Operation::Choose { .. }
        | vizier_rules::Operation::Capture { .. }
        | vizier_rules::Operation::CheckedSubtractFloorZero { .. }
        | vizier_rules::Operation::CheckedAdd { .. }
        | vizier_rules::Operation::CheckedSubtract { .. }
        | vizier_rules::Operation::CompareInt { .. }
        | vizier_rules::Operation::CheckedDivide { .. }
        | vizier_rules::Operation::CheckedNegate { .. }
        | vizier_rules::Operation::CheckedMultiply { .. }
        | vizier_rules::Operation::AsTarget { .. }
        | vizier_rules::Operation::ProposeEvent { .. }
        | vizier_rules::Operation::ProposeEventWithResult { .. }
        | vizier_rules::Operation::ProposeZoneMoveThen { .. }
        | vizier_rules::Operation::ReplaceDamage { .. }
        | vizier_rules::Operation::NativeCall { .. }
        | vizier_rules::Operation::ApplyAction { .. }
        | vizier_rules::Operation::EmitContribution { .. }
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

fn matches_event(
    event: TriggerEventKind,
    trigger: &vizier_content_magic::TriggerDefinition,
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    use TypedValue::{Integer, Object, Player};
    match event {
        TriggerEventKind::Reflexive => {
            vizier_content_magic::player_counter_payment::valid_child(ability, catalog)
                && matches!(values, [Integer(amount)] if amount.get() > 0)
        }
        TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::DungeonRoomEntered(_)
        | TriggerEventKind::DrawCard
        | TriggerEventKind::LifeGain
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::DayNightChanged
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp => values.is_empty(),
        TriggerEventKind::ZoneChange => {
            if vizier_content_magic::discarded_card_exile::is_ability(catalog, ability) {
                matches!(values, [] | [Object(_)])
            } else if trigger.captures
                == [vizier_content_magic::TriggerCapture::BattlefieldEntryActor]
            {
                (vizier_content_magic::land_entry_counter_choice::ability_amount(catalog, ability)
                    .is_some()
                    || vizier_content_magic::public_object_selection::observed_actor(catalog, ability)
                        == Some(vizier_content_magic::public_object_selection::ChoiceActor::BattlefieldEntryActor))
                    && matches!(values, [Player(_)])
            } else {
                gift::zone_matches(trigger, values)
            }
        }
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
        TriggerEventKind::MiracleRevealed
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::CreatureBlocks => matches!(values, [Object(_)]),
        TriggerEventKind::SpellCast => spell_cast_values_match(trigger, values),
        TriggerEventKind::AbilityActivated => {
            matches!(values, [Player(_)])
                || ((trigger.captures.as_slice()
                    == [vizier_content_magic::TriggerCapture::ActivatedObject]
                    || trigger.captures.as_slice()
                        == [vizier_content_magic::TriggerCapture::ActivatedStackAbility])
                    && matches!(values, [Player(_), Object(_)]))
        }
        TriggerEventKind::LandPlayed => matches!(values, [Player(_)]),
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
        TriggerEventKind::LifeChange => {
            matches!(
                trigger.captures.as_slice(),
                [vizier_content_magic::TriggerCapture::LifeLost]
            ) && matches!(values, [Integer(amount)] if amount.get() > 0)
        }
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
                if source_combat_parameters && linked_combat_source_followup(ability, catalog) {
                    return values.is_empty();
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
                        | vizier_content_magic::TriggerCapture::SpellCaster
                        | vizier_content_magic::TriggerCapture::PriorSpellsCastThisTurn
                        | vizier_content_magic::TriggerCapture::SpellManaSpent
                        | vizier_content_magic::TriggerCapture::AttackingPlayer => false,
                    })
        }
        TriggerEventKind::ControllerChanged => false,
        TriggerEventKind::BecomesUntapped => {
            trigger.subject == TriggerSubject::Source
                && trigger.controller_scope
                    == vizier_content_magic::TriggerControllerScope::SourceController
                && trigger.object_filter.is_none()
                && matches!(values, [Player(_)])
        }
        TriggerEventKind::PermanentTapped => {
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
            super::damage_triggers::captures_damage_amount(catalog, ability),
            first_parameter_is(ability, catalog, vizier_rules::ValueType::Object),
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
        || trigger.captures == [vizier_content_magic::TriggerCapture::SpellManaSpent]
        || matches!(
            trigger.captures.as_slice(),
            [vizier_content_magic::TriggerCapture::ReplicatePayments(_)]
        )
    {
        matches!(values, [Object(_), Integer(n)] if n.get() >= 0)
    } else {
        matches!(values, [Object(_)])
    }
}

// Both Hideaway modes observe a source zone change with exactly one object
// capture. Linking changes resolution ownership, never that event schema.
fn linked_hideaway_source(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    trigger.event == TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::Source
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && ability.link.is_some_and(
            |link| match vizier_content_magic::decode_hideaway(program) {
                Some((vizier_rules::HideawayProcedureKind::Inspect, _)) => {
                    link.role == AbilityLinkRole::Exiler
                }
                Some((vizier_rules::HideawayProcedureKind::ReturnToHand, _)) => {
                    link.role == AbilityLinkRole::LinkedReference
                }
                None => false,
            },
        )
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
        let source = include_str!("../../../../fixtures/cards/supported-playtest.jsonl")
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
        assert!(linked_schedule_source(source, catalog));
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
