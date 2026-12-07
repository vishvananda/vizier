use vizier_core::{EventSeq, PlayerId};

use super::{DepartureLimits, ObservedTrigger, observation};
use crate::state::{
    EffectKind, MagicEventKind, MagicState, ObjectReference, RulesSource, TypedValue,
    ZoneChangeBatch,
};

use super::super::EngineFault;
use crate::game::query::RulesQuery;
use crate::game::query_environment::RulesEnvironment;

pub(in crate::game) fn collect_zone_triggers(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    batch: &ZoneChangeBatch,
    caused_by: EventSeq,
    drawing_player: Option<PlayerId>,
    output: &mut Vec<ObservedTrigger>,
    departure_limits: &mut DepartureLimits,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut removals = Vec::new();
    let mut address = state.active_flow_address();
    loop {
        let context = state
            .flow_context(address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        if matches!(
            context.instance().status,
            crate::state::GameInstanceStatus::Running
        ) && (batch.game == address.game
            || batch.transitions.iter().any(|transition| {
                transition
                    .successors
                    .iter()
                    .any(|successor| successor.object.game == address.game)
            }))
        {
            let query = queries
                .for_flow(state, context.address())
                .map_err(|_| EngineFault::ZoneTriggerRegion)?;
            collect_in_flow(
                query,
                batch,
                caused_by,
                || observation::zone_observations(query, batch, drawing_player),
                output,
                &mut removals,
                departure_limits,
            )?;
        }
        let Some(parent) = &context.instance().parent else {
            break;
        };
        address = crate::state::FlowAddress {
            game: parent.game,
            flow: parent.flow,
        };
    }
    Ok(removals)
}

pub(super) fn collect_in_flow(
    query: RulesQuery<'_>,
    batch: &ZoneChangeBatch,
    caused_by: EventSeq,
    observations: impl FnOnce() -> Result<Vec<observation::ObservedZoneChange>, EngineFault>,
    output: &mut Vec<ObservedTrigger>,
    removals: &mut Vec<MagicEventKind>,
    departure_limits: &mut DepartureLimits,
) -> Result<(), EngineFault> {
    removals.extend(super::super::haunt::removals(query));
    let sources = observation::trigger_sources(query, batch)?;
    let mut delayed = query
        .effects()
        .filter(|(_, effect)| effect.flow.is_none_or(|flow| flow == query.address().flow))
        .filter_map(|(id, effect)| {
            let EffectKind::DelayedTrigger(trigger) = &effect.kind else {
                return None;
            };
            ((trigger.event_kind == super::super::schedule::CATALOG_EVENT_SCHEDULE
                || trigger.event_kind == super::super::schedule::CATALOG_SPELL_CAST_SCHEDULE
                || trigger.event_kind == super::super::schedule::NEXT_SPELL_ABILITY_SCHEDULE)
                && query.duration_active(&effect.duration))
            .then_some((id, effect, trigger, false))
        })
        .collect::<Vec<_>>();
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_delayed_trigger_scan(query.effects().count(), delayed.len());
    if sources.is_empty() && delayed.is_empty() && departure_limits.is_empty() {
        return Ok(());
    }
    for observed_zone_change in observations()? {
        collect_catalog_triggers(
            query,
            &sources,
            &observed_zone_change,
            caused_by,
            output,
            removals,
        )?;
        departure_limits.collect(query, &observed_zone_change, caused_by, output, removals)?;
        for (id, effect, delayed_trigger, consumed) in &mut delayed {
            if *consumed {
                continue;
            }
            let next_spell =
                delayed_trigger.event_kind == super::super::schedule::NEXT_SPELL_ABILITY_SCHEDULE;
            if delayed_trigger.event_kind == super::super::schedule::CATALOG_SPELL_CAST_SCHEDULE
                || next_spell
            {
                if !observation::is_spell_cast(&observed_zone_change) {
                    continue;
                }
                let ability = query
                    .pack
                    .catalog()
                    .ability(delayed_trigger.ability)
                    .ok_or(EngineFault::AbilityDefinition)?;
                let controller = effect
                    .controller
                    .ok_or(EngineFault::UnsupportedTriggerEffect)?;
                let RulesSource::Object(source) = &effect.source else {
                    return Err(EngineFault::UnsupportedTriggerEffect);
                };
                if !observation::spell_cast_matches(
                    query,
                    ability,
                    &observed_zone_change,
                    controller,
                    if next_spell {
                        &observed_zone_change.reference
                    } else {
                        source
                    },
                )? {
                    continue;
                }
                let next_cast_copy = vizier_content_magic::next_spell_copy::is_payload(
                    query.pack.catalog(),
                    ability,
                );
                let captured = if next_cast_copy {
                    if next_spell
                        || !super::super::effect_capture_layout::delayed_registration_disclosable(
                            query.pack.catalog(),
                            effect.program,
                            delayed_trigger,
                            &effect.captured,
                        )
                    {
                        return Err(EngineFault::UnsupportedTriggerEffect);
                    }
                    super::super::storm::cast_captures(
                        query,
                        ability,
                        &observed_zone_change.reference,
                        observed_zone_change.controller,
                    )?
                } else {
                    effect.captured.clone()
                };
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: if next_spell {
                        observed_zone_change.reference.clone()
                    } else {
                        source.clone()
                    },
                    controller,
                    caused_by,
                    captured,
                });
                if next_cast_copy {
                    *consumed = true;
                    removals.push(MagicEventKind::EffectRemoved {
                        effect: *id,
                        before: (*effect).clone(),
                    });
                } else if next_spell {
                    removals.push(super::super::schedule::consume_next_spell_grant(
                        effect,
                        observed_zone_change.reference.clone(),
                        ability.id,
                    ));
                }
                continue;
            }
            let Some(TypedValue::Object(tracked)) = effect.captured.last() else {
                return Err(EngineFault::UnsupportedTriggerEffect);
            };
            let subject_matches = match tracked {
                ObjectReference::Live(object) => {
                    *object == observed_zone_change.old_object
                        || observed_zone_change.reference == ObjectReference::Live(*object)
                }
                ObjectReference::LastKnown(last_known) => {
                    Some(*last_known) == observed_zone_change.old_lki
                }
            };
            if !subject_matches {
                continue;
            }
            let ability = query
                .pack
                .catalog()
                .ability(delayed_trigger.ability)
                .ok_or(EngineFault::AbilityDefinition)?;
            if ability.trigger.as_ref().is_none_or(|trigger| {
                trigger.event != vizier_content_magic::TriggerEventKind::ZoneChange
            }) {
                continue;
            }
            if observed_zone_change.to == Some(vizier_content_magic::AbilityZone::Battlefield)
                && crate::game::aura_reanimation::registration_matches(
                    query.pack.catalog(),
                    effect.program,
                    delayed_trigger,
                )
            {
                continue;
            }
            if observation::delayed_zone_trigger_matches(ability, &observed_zone_change)? {
                let RulesSource::Object(source) = &effect.source else {
                    return Err(EngineFault::UnsupportedTriggerEffect);
                };
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: source.clone(),
                    controller: effect
                        .controller
                        .ok_or(EngineFault::UnsupportedTriggerEffect)?,
                    caused_by,
                    captured: if ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger
                            .captures
                            .contains(&vizier_content_magic::TriggerCapture::ZoneChangeSuccessor)
                    }) {
                        let mut values = effect.captured[..effect.captured.len() - 1].to_vec();
                        values.push(TypedValue::Object(
                            observed_zone_change.successor.map_or_else(
                                || observed_zone_change.reference.clone(),
                                ObjectReference::Live,
                            ),
                        ));
                        values
                    } else {
                        effect.captured[..effect.captured.len() - 1].to_vec()
                    },
                });
                removals.push(MagicEventKind::EffectRemoved {
                    effect: *id,
                    before: (*effect).clone(),
                });
            }
        }
    }
    Ok(())
}

fn collect_catalog_triggers(
    query: RulesQuery<'_>,
    sources: &[observation::TriggerSource],
    observed_zone_change: &observation::ObservedZoneChange,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    designations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    for source in sources {
        for ability in source
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
            .filter(|ability| {
                !super::super::trigger_once_each_turn::observes_death(ability)
                    && ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.observes(vizier_content_magic::TriggerEventKind::ZoneChange)
                    })
            })
        {
            if observation::trigger_matches(query, source, ability, observed_zone_change)? {
                let count = match source.reference {
                    ObjectReference::Live(object) => super::super::trigger_once_each_turn::admit(
                        query,
                        object,
                        ability,
                        designations,
                    )?,
                    // One-use death observers are collected from the pre-event state.
                    ObjectReference::LastKnown(_) => 1,
                };
                if count == 0 {
                    continue;
                }
                output.extend(std::iter::repeat_n(ObservedTrigger {
                    address: source.address,
                    ability: ability.clone(),
                    source: source.reference.clone(),
                    controller: source.controller,
                    caused_by,
                    captured: if ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.captures == [vizier_content_magic::TriggerCapture::BattlefieldEntryActor]
                    }) {
                        vec![TypedValue::Player(observed_zone_change.battlefield_actor
                            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?)]
                    } else if vizier_content_magic::discarded_card_exile::is_ability(query.pack.catalog(), ability)
                        && observed_zone_change.to != Some(vizier_content_magic::AbilityZone::Graveyard)
                    {
                        // The trigger still exists. A discard that arrived in a different
                        // zone cannot be exiled from this graveyard incarnation.
                        Vec::new()
                    } else {
                        let reference = if ability.trigger.as_ref().is_some_and(|trigger| {
                            trigger.captures
                                == [vizier_content_magic::TriggerCapture::SourceZoneChangeSuccessor]
                        }) {
                            super::super::trigger_reference::source_departure_capture(
                                query,
                                &source.reference,
                            )
                        } else if ability.trigger.as_ref().is_some_and(|trigger| {
                            trigger
                                .captures
                                .contains(&vizier_content_magic::TriggerCapture::ZoneChangePredecessor)
                        }) {
                            ObjectReference::LastKnown(
                                observed_zone_change
                                    .old_lki
                                    .ok_or(EngineFault::ZoneTriggerMissingMetadata)?,
                            )
                        } else if ability.trigger.as_ref().is_some_and(|trigger| {
                            trigger
                                .captures
                                .contains(&vizier_content_magic::TriggerCapture::ZoneChangeSuccessor)
                        }) {
                            observed_zone_change.successor.map_or_else(
                                || observed_zone_change.reference.clone(),
                                ObjectReference::Live,
                            )
                        } else if vizier_content_magic::attached_entry_power_damage_program::is_ability(query.pack.catalog(), ability) {
                            entry_attachment(query, &source.reference, observed_zone_change)
                                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?
                        } else if ability.trigger.as_ref().is_some_and(|trigger| {
                            trigger.subject == vizier_content_magic::TriggerSubject::DamagedByAttachedSourceThisTurn
                        }) {
                            super::super::query::attached_object_for_reference(query, &source.reference)
                                .map(ObjectReference::Live)
                                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?
                        } else {
                            observed_zone_change.reference.clone()
                        };
                        let mut captured = super::super::exploit::captures(
                            ability,
                            source.old_object,
                            observed_zone_change.reason,
                            reference,
                        );
                        if ability.trigger.as_ref().is_some_and(|trigger| {
                            trigger.captures == [vizier_content_magic::TriggerCapture::SourceCastFromHand]
                        }) {
                            captured.push(TypedValue::Player(
                                observed_zone_change
                                    .hand_caster
                                    .unwrap_or(source.controller),
                            ));
                            captured.push(TypedValue::Integer(
                                i64::from(observed_zone_change.hand_caster.is_some()).into(),
                            ));
                        }
                        if ability.trigger.as_ref().is_some_and(|trigger| {
                            trigger.captures == [vizier_content_magic::TriggerCapture::GiftRecipient]
                        }) && let Some(player) = observed_zone_change.gift.recipient()
                        {
                            captured.push(TypedValue::Player(player));
                        }
                        if ability.trigger.as_ref().is_some_and(|trigger| {
                            trigger.captures == [vizier_content_magic::TriggerCapture::TimesKicked]
                        }) {
                            let count = match observed_zone_change.kicker_payment {
                                observation::KickerPayment::Paid(count) => count,
                                observation::KickerPayment::Unpaid => 0,
                            };
                            captured.push(TypedValue::Integer(i64::from(count).into()));
                        }
                        if ability.trigger.as_ref().is_some_and(|trigger| {
                            matches!(
                                trigger.captures.as_slice(),
                                [vizier_content_magic::TriggerCapture::SquadPayments(_)]
                            )
                        }) {
                            captured.push(TypedValue::Integer(
                                i64::from(
                                    observed_zone_change
                                        .repeated_cost_payments
                                        .get(&ability.id)
                                        .copied()
                                        .unwrap_or(0),
                                )
                                .into(),
                            ));
                        }
                        captured
                    },
                }, count));
            }
        }
        collect_cast_triggers(
            query,
            source,
            observed_zone_change,
            caused_by,
            output,
            designations,
        )?;
    }
    Ok(())
}

fn collect_cast_triggers(
    query: RulesQuery<'_>,
    source: &observation::TriggerSource,
    observed: &observation::ObservedZoneChange,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    designations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    use vizier_content_magic::TriggerEventKind;
    let ObjectReference::Live(object) = source.reference else {
        return Ok(());
    };
    if source.last_known
        || (source.stack_source && source.reference != observed.reference)
        || !observation::is_spell_cast(observed)
    {
        return Ok(());
    }
    for ability in source
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .filter(|ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.observes(TriggerEventKind::SpellCast))
        })
    {
        if !observation::spell_cast_matches(
            query,
            ability,
            observed,
            source.controller,
            &source.reference,
        )? {
            continue;
        }
        let count =
            super::super::trigger_once_each_turn::admit(query, object, ability, designations)?;
        if count == 0 {
            continue;
        }
        let captured = super::super::storm::cast_captures(
            query,
            ability,
            &observed.reference,
            observed.controller,
        )?;
        output.extend(std::iter::repeat_n(
            ObservedTrigger {
                address: source.address,
                ability: ability.clone(),
                source: source.reference.clone(),
                controller: source.controller,
                caused_by,
                captured,
            },
            count,
        ));
    }
    Ok(())
}

// The entering Aura's relation is applied after the zone-move observation.
// Its retained spell announcement already identifies the exact host; no later
// same-card incarnation or unrelated historical relation may substitute for it.
fn entry_attachment(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    observed: &observation::ObservedZoneChange,
) -> Option<ObjectReference> {
    if let Some(object) = super::super::query::attached_object_for_reference(query, source) {
        return Some(ObjectReference::Live(object));
    }
    let previous = query.last_known(observed.old_lki?)?;
    let crate::state::ObjectRole::Spell(spell) = &previous.object.role else {
        return None;
    };
    let mut targets = spell.choices.targets();
    let crate::state::TargetRef::Object(host) = targets.next()? else {
        return None;
    };
    targets
        .next()
        .is_none()
        .then_some(ObjectReference::Live(*host))
}
