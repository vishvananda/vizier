use super::{
    CheckedI64, EngineFault, EventSeq, ObjectReference, ObjectRole, ObservedTrigger, PlayerId,
    SourceTapCondition, TriggerCapture, TypedValue, ZoneKind, card_definition, trigger_controller,
};
use crate::game::boundary::BoundaryTransition;
use crate::game::{query::RulesQuery, schedule, trigger_condition};
use vizier_content_magic::EventRole;

#[cfg(test)]
#[path = "triggers_step_tests.rs"]
mod tests;

#[derive(Clone, Copy)]
pub(in crate::game) struct BoundaryTriggerObservation<'a> {
    pub(in crate::game) transition: &'a BoundaryTransition,
    pub(in crate::game) caused_by: EventSeq,
    pub(in crate::game) turn_start: Option<(PlayerId, CheckedI64)>,
}

pub(in crate::game) fn collect_boundary_triggers(
    query: RulesQuery<'_>,
    observation: BoundaryTriggerObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let effects_empty = query.magic_state().effects().is_empty();
    if !query.pack.has_step_triggers() && !query.pack.has_suspend() && effects_empty {
        return Ok(());
    }
    collect_boundary_triggers_inner(query, observation, output)
}

#[cold]
#[inline(never)]
fn collect_boundary_triggers_inner(
    query: RulesQuery<'_>,
    observation: BoundaryTriggerObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    // The caller keeps the triggers of earlier steps in the same list.
    let earlier = output.len();
    let BoundaryTriggerObservation {
        transition,
        caused_by,
        turn_start: _,
    } = observation;
    let Some(boundary) = super::step_boundary::started(transition) else {
        if !query.magic_state().effects().is_empty() {
            schedule::collect_boundary_triggers(query, transition, caused_by, output)?;
        }
        return Ok(());
    };
    let active = boundary.active_player;
    collect_source_triggers(query, &boundary, observation, output)?;
    if (query.pack.has_suspend() || !query.magic_state().effects().is_empty())
        && let Some(active) = active
        && super::step_boundary::matches(vizier_content_magic::TriggerStep::Upkeep, boundary.part)
    {
        crate::game::gained_suspend::collect_upkeep(query, active, caused_by, output);
    }
    if !query.magic_state().effects().is_empty() {
        collect_created(query, &boundary, caused_by, output)?;
        schedule::collect_boundary_triggers(query, transition, caused_by, output)?;
    }
    if output.len() > earlier {
        crate::game::granted_grantor::bind(
            query.magic_state(),
            query.pack.catalog(),
            query.characteristic_rules,
            &mut output[earlier..],
        )?;
    }
    Ok(())
}

/// Scan active sources in their existing order for this step boundary.
fn collect_source_triggers(
    query: RulesQuery<'_>,
    boundary: &crate::game::boundary::BoundaryOccurrence,
    observation: BoundaryTriggerObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let active = boundary.active_player;
    let BoundaryTriggerObservation {
        caused_by,
        turn_start,
        ..
    } = observation;
    if query.pack.has_step_triggers() || !query.magic_state().effects().is_empty() {
        for source in super::step_sources::iter(query) {
            let Some(object) = query.object(source) else {
                continue;
            };
            let source_characteristics;
            let (source_zone, permanent, source_controller, source_abilities) = match &object.role {
                // Every permanent is a source, a token too (rules 111.4 and
                // 603.2b). Its current abilities say what it observes.
                ObjectRole::Permanent(permanent) if !permanent.phased_out => {
                    source_characteristics = query
                        .current_characteristics_shared(source)
                        .map_err(|_| EngineFault::Characteristics)?;
                    (
                        vizier_content_magic::AbilityZone::Battlefield,
                        Some(permanent),
                        source_characteristics
                            .controller
                            .ok_or(EngineFault::TriggerPlayer)?,
                        source_characteristics.abilities.as_slice(),
                    )
                }
                ObjectRole::ZoneCard => {
                    let Some(definition) = card_definition(object) else {
                        continue;
                    };
                    let region = query
                        .active_game()
                        .regions
                        .get(object.location.region)
                        .ok_or(EngineFault::ProgramEvaluation)?;
                    let source_zone = match region.kind {
                        ZoneKind::Graveyard => vizier_content_magic::AbilityZone::Graveyard,
                        ZoneKind::Exile => vizier_content_magic::AbilityZone::Exile,
                        // A face-up scheme or plane functions there (rules 901.7
                        // and 904.8).
                        ZoneKind::Command => vizier_content_magic::AbilityZone::Command,
                        _ => continue,
                    };
                    (
                        source_zone,
                        None,
                        // The planar controller controls a face-up plane.
                        crate::game::variant_deck::command_source(query, source)
                            .map(|(controller, _)| controller)
                            .or_else(|| query.owner(source))
                            .ok_or(EngineFault::TriggerPlayer)?,
                        query
                            .pack
                            .default_face(definition)
                            .map_or(&[][..], |face| face.abilities.as_slice()),
                    )
                }
                ObjectRole::Emblem { controller } => {
                    let Some(definition) =
                        crate::state::emblem::object_template(query.pack, object)
                    else {
                        return Err(EngineFault::AbilityDefinition);
                    };
                    (
                        vizier_content_magic::AbilityZone::Command,
                        None,
                        *controller,
                        query
                            .pack
                            .default_face(definition)
                            .map_or(&[][..], |face| face.abilities.as_slice()),
                    )
                }
                ObjectRole::Permanent(_)
                | ObjectRole::Spell(_)
                | ObjectRole::StackAbility(_)
                | ObjectRole::InherentAbility(_) => continue,
            };
            for ability in step_definitions(query, source_abilities) {
                if !ability.active_zones.zones.contains(&source_zone) {
                    continue;
                }
                if query
                    .pack
                    .catalog()
                    .registries
                    .mechanics
                    .id_for("casting.suspend")
                    == Some(ability.mechanic)
                    && !crate::game::suspend::source_is_suspended(query, source)
                {
                    continue;
                }
                let trigger = ability
                    .trigger
                    .as_ref()
                    .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
                if trigger.from_zone.is_some()
                    || trigger.to_zone.is_some()
                    || trigger.object_filter.is_some()
                    || trigger.exclude_source
                    || !step_trigger_subject_supported(trigger.subject)
                {
                    return Err(EngineFault::TriggerConditionProgramUnhandled);
                }
                let step_matches = trigger.step.is_some_and(|step| {
                    super::step_boundary::matches(step, boundary.part)
                        && !(step == vizier_content_magic::TriggerStep::SecondMainPhase
                            && query.active_flow().turn.past_second_main())
                });
                let source_tap_holds = permanent.map_or(
                    trigger.source_tap_condition == SourceTapCondition::Any,
                    |permanent| {
                        trigger_condition::source_holds(trigger.source_tap_condition, permanent)
                    },
                );
                let source_reference = ObjectReference::Live(source);
                if !step_matches || !source_tap_holds {
                    continue;
                }
                // Test at observation only (603.2). The ordinary boundary capture
                // then keeps this player independently of the source's controller.
                if trigger.subject == vizier_content_magic::TriggerSubject::OtherPlayerStep
                    && active.is_none_or(|player| player == source_controller)
                {
                    continue;
                }
                let uses_attached = ability
                    .traits
                    .contains(&vizier_content_magic::AbilityTrait::UsesAttachedObject);
                let attached = if uses_attached {
                    query.attached_object(source)
                } else {
                    None
                };
                let attached_controller =
                    super::step_attachment::controller(query, source, attached)?;
                if uses_attached && attached_controller.is_none() {
                    continue;
                }
                let Some(trigger_controller) = trigger_controller::for_active_player(
                    query,
                    source,
                    trigger.controller_scope,
                    source_controller,
                    attached_controller,
                    uses_attached,
                    active,
                )?
                else {
                    continue;
                };
                // At observation time use the player on this boundary, which
                // can differ from the query's current turn in a nested flow.
                let step_player_condition = trigger
                    .condition_program
                    .and_then(|id| query.pack.catalog().program(id))
                    .is_some_and(|program| {
                        matches!(program.parameters.as_slice(), [controller, player]
                    if controller.value_type == vizier_rules::ValueType::Player
                        && player.value_type == vizier_rules::ValueType::Player)
                            || program
                                .captures
                                .iter()
                                .any(|capture| capture.tag == EventRole::Player.capture_tag())
                    });
                if step_player_condition && active.is_none() {
                    continue;
                }
                let condition_captures = if step_player_condition {
                    active
                        .map(TypedValue::Player)
                        .into_iter()
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                if !trigger_condition::boundary_holds_with_captures(
                    query,
                    &source_reference,
                    trigger_controller,
                    ability,
                    &condition_captures,
                )? || !trigger_condition::event::holds_at(
                    query,
                    (&source_reference, trigger_controller),
                    ability,
                    &condition_captures,
                )? {
                    continue;
                }
                let mut captured = if trigger.captures.as_slice()
                    == [TriggerCapture::DamagedBySourceThisTurnDied]
                {
                    if crate::game::turn_history::damage_death_receipts(query, &source_reference)
                        .next()
                        .is_none()
                    {
                        continue;
                    }
                    Vec::new()
                } else {
                    boundary_captures(&trigger.captures, active, turn_start, attached)?
                };
                if trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject
                    && !trigger
                        .captures
                        .contains(&TriggerCapture::StepAttachedObject)
                    && crate::game::trigger_capture_schema::captures_attached_object(
                        trigger,
                        ability,
                        query.pack.catalog(),
                    )
                {
                    captured.push(TypedValue::Object(ObjectReference::Live(
                        attached.ok_or(EngineFault::TriggerConditionProgramUnhandled)?,
                    )));
                }
                append_instances(
                    query,
                    source,
                    source_abilities,
                    ObservedTrigger {
                        address: query.address(),
                        ability: ability.clone(),
                        source: source_reference,
                        controller: trigger_controller,
                        caused_by,
                        captured,
                    },
                    output,
                )?;
            }
        }
    }
    Ok(())
}

/// The recurring created abilities of this step or phase (rules 603.2b and
/// 603.7). The schedule plan fires and removes a watcher of the next one.
fn collect_created(
    query: RulesQuery<'_>,
    boundary: &crate::game::boundary::BoundaryOccurrence,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    use crate::game::created_watchers;
    let watched = vizier_content_magic::TriggerEventKind::StepOrPhase;
    for created in created_watchers::watching(query, watched)? {
        if !created.once() {
            output.extend(created_watchers::step_trigger(
                query,
                &created,
                (boundary.part, boundary.active_player),
                caused_by,
            )?);
        }
    }
    Ok(())
}

fn step_definitions<'a>(
    query: RulesQuery<'a>,
    abilities: &[vizier_content_magic::AbilityDefId],
) -> Vec<&'a vizier_content_magic::AbilityDefinition> {
    // Filter before allocating: ordinary mana and non-step abilities need no
    // temporary collection. Keep definition order and visit each definition
    // once; append_instances still accounts for repeated granted instances.
    let mut definitions: Vec<_> = abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .filter(|ability| {
            ability.kind == vizier_content_magic::AbilityKind::Triggered
                && ability
                    .traits
                    .contains(&vizier_content_magic::AbilityTrait::TriggeredAbility)
                && ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == vizier_content_magic::TriggerEventKind::StepOrPhase
                })
                && ability.programs.resolution.is_some()
                && !crate::game::rebound::is_ability(query.pack, ability)
        })
        .collect();
    definitions.sort_unstable_by_key(|ability| ability.id);
    definitions.dedup_by_key(|ability| ability.id);
    definitions
}

fn append_instances(
    query: RulesQuery<'_>,
    source: vizier_core::ObjectId,
    abilities: &[vizier_content_magic::AbilityDefId],
    trigger: ObservedTrigger,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let count = if query
        .object(source)
        .is_some_and(|object| matches!(object.role, ObjectRole::Emblem { .. }))
    {
        // An emblem contributes its verified command-zone abilities directly.
        // Its ability instances do not need permanent characteristics.
        abilities
            .iter()
            .filter(|id| **id == trigger.ability.id)
            .count()
    } else {
        query
            .ability_instance_count(source, trigger.ability.id, abilities)
            .map_err(|_| EngineFault::Characteristics)?
    };
    output.extend(std::iter::repeat_n(trigger, count));
    Ok(())
}

fn step_trigger_subject_supported(subject: vizier_content_magic::TriggerSubject) -> bool {
    matches!(
        subject,
        vizier_content_magic::TriggerSubject::Any
            | vizier_content_magic::TriggerSubject::OtherPlayerStep
            | vizier_content_magic::TriggerSubject::Source
            | vizier_content_magic::TriggerSubject::AttachedObject
    )
}

fn boundary_captures(
    captures: &[TriggerCapture],
    active: Option<PlayerId>,
    turn_start: Option<(PlayerId, CheckedI64)>,
    attached: Option<vizier_core::ObjectId>,
) -> Result<Vec<TypedValue>, EngineFault> {
    let mut values = active
        .map(TypedValue::Player)
        .into_iter()
        .collect::<Vec<_>>();
    for capture in captures {
        match capture {
            TriggerCapture::StepAttachedObject => {
                values.push(TypedValue::Object(ObjectReference::Live(
                    attached.ok_or(EngineFault::TriggerConditionProgramUnhandled)?,
                )));
            }
            TriggerCapture::ActivePlayerUntappedLandsAtTurnStart => {
                let Some((snapshot_player, count)) = turn_start else {
                    return Err(EngineFault::TriggerConditionProgramUnhandled);
                };
                if Some(snapshot_player) != active {
                    return Err(EngineFault::TriggerPlayer);
                }
                values.push(TypedValue::Integer(count));
            }
            TriggerCapture::DamagedBySourceThisTurnDied
            | TriggerCapture::LifeLost
            | TriggerCapture::LifeGained
            | TriggerCapture::DefendingPlayer
            | TriggerCapture::EnlistedCreature
            | TriggerCapture::ActivatedStackAbility
            | TriggerCapture::ActivatedObject
            | TriggerCapture::SourceZoneChangeSuccessor
            | TriggerCapture::ZoneChangeSuccessor
            | TriggerCapture::ZoneChangePredecessor
            | TriggerCapture::GiftRecipient
            | TriggerCapture::ExploitedBySource
            | TriggerCapture::ConspirePaid
            | TriggerCapture::ReplicatePayments(_)
            | TriggerCapture::SquadPayments(_)
            | TriggerCapture::TimesKicked
            | TriggerCapture::PaidCounterAmount
            | TriggerCapture::SourceCastFromHand
            | TriggerCapture::PriorSpellsCastThisTurn
            | TriggerCapture::PriorQualifiedCasts(_)
            | TriggerCapture::SpellManaSpent
            | TriggerCapture::SpellColorsSpent
            | TriggerCapture::SpellColoredManaSpent
            | TriggerCapture::DamageRecipientObject
            | TriggerCapture::AttackingPlayer
            | TriggerCapture::BattlefieldEntryActor
            | TriggerCapture::DrawingPlayer
            | TriggerCapture::BattlefieldEntryController
            | TriggerCapture::DiscardCauseController
            | TriggerCapture::DiscardingPlayer
            | TriggerCapture::EventMembers
            | TriggerCapture::BlockPairMembers
            | TriggerCapture::SpellCaster => {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
        }
    }
    Ok(values)
}
