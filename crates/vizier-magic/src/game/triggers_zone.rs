use std::collections::BTreeSet;

use vizier_content_magic::AbilityZone;
use vizier_core::{EventSeq, PlayerId};

use super::departure_limits::instances::Before;
use super::{DepartureLimits, ObservedTrigger, observation};
use crate::game::trigger_rule::{Cause, Rules};
use crate::state::{
    EffectKind, MagicEventKind, MagicState, ObjectReference, RulesSource, TypedValue,
    ZoneChangeBatch,
};

#[path = "triggers_zone_created.rs"]
mod created_watch;

#[path = "triggers_mana_spent.rs"]
mod mana_spent;

#[path = "triggers_zone_grouped.rs"]
pub(super) mod grouped;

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

/// The delayed triggered abilities of this flow that watch zone changes, each
/// with whether this batch has used it up.
/// Whether a card left a graveyard for a hand or a library.
fn leaves_graveyard_unseen(change: &observation::ObservedZoneChange) -> bool {
    change.from == Some(AbilityZone::Graveyard)
        && matches!(change.to, Some(AbilityZone::Hand | AbilityZone::Library))
}

fn watching_effects(
    query: RulesQuery<'_>,
) -> (
    Vec<(
        crate::state::EffectId,
        &crate::state::EffectState,
        &crate::state::DelayedTriggerEffect,
        bool,
    )>,
    usize,
) {
    if !query.has_effects() {
        return (Vec::new(), 0);
    }
    let mut scanned = 0usize;
    let delayed = query
        .effects()
        .inspect(|_| scanned += 1)
        .filter(|(_, effect)| effect.flow.is_none_or(|flow| flow == query.address().flow))
        .filter_map(|(id, effect)| {
            let EffectKind::DelayedTrigger(trigger) = &effect.kind else {
                return None;
            };
            ((trigger.event_kind == super::super::schedule::CATALOG_EVENT_SCHEDULE
                || trigger.event_kind == super::super::schedule::CATALOG_SPELL_CAST_SCHEDULE
                || trigger.event_kind == super::super::schedule::CREATED_WATCH_SCHEDULE
                || trigger.event_kind == super::super::schedule::CREATED_NEXT_SCHEDULE)
                && query.duration_active(&effect.duration))
            .then_some((id, effect, trigger, false))
        })
        .collect::<Vec<_>>();
    (delayed, scanned)
}

/// Whether the batch casts a spell that a card in a graveyard or exile can observe.
fn graveyard_casts_possible(query: RulesQuery<'_>, batch: &ZoneChangeBatch) -> bool {
    if query.pack.graveyard_cast_triggers.is_empty() && query.pack.exile_triggers.is_empty() {
        return false;
    }
    if !batch
        .transitions
        .iter()
        .flat_map(|transition| &transition.successors)
        .any(|successor| matches!(successor.object.role, crate::state::ObjectRole::Spell(_)))
    {
        return false;
    }
    if !query.pack.exile_triggers.is_empty()
        && query
            .optional_location(crate::state::ZoneKind::Exile, None)
            .is_some_and(|exile| !query.objects_in(exile).is_empty())
    {
        return true;
    }
    if !query.pack.graveyard_cast_triggers.is_empty() {
        for &player in &query.active_game().player_ring {
            let Some(graveyard) =
                query.optional_location(crate::state::ZoneKind::Graveyard, Some(player))
            else {
                continue;
            };
            for &object in query.objects_in(graveyard) {
                let may_trigger = query
                    .object(object)
                    .and_then(|st| st.representation.card_like()?.card_definition())
                    .is_none_or(|def| query.pack.card_has_non_battlefield_trigger(def));
                if may_trigger {
                    return true;
                }
            }
        }
    }
    false
}

fn zone_kind_to_ability_zone(kind: crate::state::ZoneKind) -> Option<AbilityZone> {
    use crate::state::ZoneKind;
    match kind {
        ZoneKind::Battlefield => Some(AbilityZone::Battlefield),
        ZoneKind::Graveyard => Some(AbilityZone::Graveyard),
        ZoneKind::Hand => Some(AbilityZone::Hand),
        ZoneKind::Library => Some(AbilityZone::Library),
        ZoneKind::Stack => Some(AbilityZone::Stack),
        ZoneKind::Exile => Some(AbilityZone::Exile),
        ZoneKind::Command => Some(AbilityZone::Command),
        ZoneKind::Ante => None,
    }
}

fn ability_zone_matches(expected: Option<AbilityZone>, actual: Option<AbilityZone>) -> bool {
    match expected {
        None | Some(AbilityZone::Any) => true,
        Some(zone) => actual == Some(zone),
    }
}

/// Fast pre-filter proving none of `sources` can observe any transition in
/// `batch` based purely on `(from_zone, to_zone)`.
fn batch_can_match_sources(
    query: RulesQuery<'_>,
    batch: &ZoneChangeBatch,
    sources: &[observation::TriggerSource],
) -> bool {
    use vizier_content_magic::TriggerEventKind;
    // Direct creation supplies battlefield entry observations separately,
    // with no predecessor transitions for this filter to inspect.
    if batch.transitions.is_empty() {
        return true;
    }
    let catalog = query.pack.catalog();
    let regions = &query.active_game().regions;
    for source in sources {
        for &ability_id in &source.abilities {
            let Some(ability) = catalog.ability(ability_id) else {
                return true;
            };
            let Some(trigger) = ability.trigger.as_ref() else {
                continue;
            };
            for event in
                std::iter::once(trigger.event).chain(trigger.additional_events.iter().copied())
            {
                if event != TriggerEventKind::ZoneChange {
                    return true;
                }
                for transition in &batch.transitions {
                    let from = regions
                        .get(transition.from.location.region)
                        .and_then(|r| zone_kind_to_ability_zone(r.kind));
                    if !ability_zone_matches(trigger.from_zone, from) {
                        continue;
                    }
                    if transition.successors.is_empty() {
                        if trigger.to_zone.is_none() || trigger.to_zone == Some(AbilityZone::Any) {
                            return true;
                        }
                    } else {
                        for successor in &transition.successors {
                            let to = regions
                                .get(successor.to.location.region)
                                .and_then(|r| zone_kind_to_ability_zone(r.kind));
                            if ability_zone_matches(trigger.to_zone, to) {
                                return true;
                            }
                        }
                    }
                }
            }
        }
    }
    false
}

/// What a zone change did, as a rule about triggers reads it.
fn rule_cause(change: &observation::ObservedZoneChange) -> Cause {
    if observation::is_spell_cast(change) {
        return Cause::cast_or_copy(change.reference.clone());
    }
    Cause::zone_change(
        change.from,
        change.to,
        change.old_lki.map(ObjectReference::LastKnown),
        &change.reference,
    )
}

/// The values that a watcher of the next spell copy captures at the cast.
fn copy_captures(
    query: RulesQuery<'_>,
    ability: &vizier_content_magic::AbilityDefinition,
    (effect, delayed_trigger): (
        &crate::state::EffectState,
        &crate::state::DelayedTriggerEffect,
    ),
    observed: &observation::ObservedZoneChange,
) -> Result<Vec<TypedValue>, EngineFault> {
    if !super::super::effect_capture_layout::delayed_registration_disclosable(
        query.pack.catalog(),
        effect.program,
        delayed_trigger,
        &effect.captured,
    ) {
        return Err(EngineFault::UnsupportedTriggerEffect);
    }
    super::super::storm::cast_captures(query, ability, &observed.reference, observed.controller)
}

/// Binds the records that awaited a spell which became cast. A granted
/// cascade or storm is an ability of this spell, so it triggers on this cast
/// (rules 601.2i, 702.40b and 702.85c).
fn bind_spell_changes(
    query: RulesQuery<'_>,
    (rules, cause): (&Rules, &[Cause]),
    observed: &observation::ObservedZoneChange,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    removals: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(caster) = observed
        .controller
        .filter(|_| observation::is_spell_cast(observed))
    else {
        return Ok(());
    };
    let abilities = crate::game::spell_change::bind(query, &observed.reference, caster, removals)?;
    let ObjectReference::Live(spell) = observed.reference else {
        return Ok(());
    };
    if abilities.is_empty() {
        return Ok(());
    }
    let source = observation::TriggerSource {
        address: query.address(),
        reference: observed.reference.clone(),
        old_object: spell,
        abilities,
        controller: caster,
        last_known: false,
        stack_source: true,
    };
    let casts = output.len();
    collect_cast_triggers(
        query,
        &source,
        AbilityZone::Stack,
        observed,
        caused_by,
        output,
        removals,
    )?;
    rules.apply(query, output, casts, cause);
    Ok(())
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
    if query.has_effects() {
        removals.extend(super::super::haunt::removals(query));
    }
    let mut sources = departure_limits.before.sources(query, batch)?;
    emblem_sources(query, &mut sources)?;
    graveyard_zone_sources(query, batch, &mut sources)?;
    sources.extend(exile_card_sources(query)?);
    let (mut delayed, scanned) = watching_effects(query);
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_delayed_trigger_scan(scanned, delayed.len());
    #[cfg(not(any(test, feature = "runtime-profiling")))]
    let _ = scanned;
    let no_match = (sources.is_empty() || !batch_can_match_sources(query, batch, &sources))
        && delayed.is_empty()
        && departure_limits.is_empty()
        && !graveyard_casts_possible(query, batch)
        && (!(query.has_effects() || query.pack.links_spell_triggers())
            || !crate::game::spell_change::awaits_cast(query, batch))
        && !mana_spent::awaits(batch);
    if no_match {
        if crate::state::verifying_memos() && !sources.is_empty() {
            let mut ref_out = Vec::new();
            let mut ref_rem = Vec::new();
            let obs = observations()?;
            collect_in_flow_matched(
                query,
                &sources,
                &mut delayed,
                obs,
                caused_by,
                &mut ref_out,
                &mut ref_rem,
                departure_limits,
            )?;
            assert!(
                ref_out.is_empty() && ref_rem.is_empty(),
                "zone trigger pre-filter missed observed triggers"
            );
        }
        return Ok(());
    }
    let observations = observations()?;
    collect_in_flow_matched(
        query,
        &sources,
        &mut delayed,
        observations,
        caused_by,
        output,
        removals,
        departure_limits,
    )
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined slow path of collect_in_flow"
)]
fn collect_in_flow_matched(
    query: RulesQuery<'_>,
    sources: &[observation::TriggerSource],
    delayed: &mut [(
        crate::state::EffectId,
        &crate::state::EffectState,
        &crate::state::DelayedTriggerEffect,
        bool,
    )],
    observations: Vec<observation::ObservedZoneChange>,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    removals: &mut Vec<MagicEventKind>,
    departure_limits: &mut DepartureLimits,
) -> Result<(), EngineFault> {
    // A batch casts at most one spell.
    let query = observations
        .iter()
        .find_map(|observed| match observed.reference {
            ObjectReference::Live(spell) if observation::is_spell_cast(observed) => Some(spell),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        })
        .map_or(query, |spell| query.of_casting(spell));
    let rules = Rules::zone_change(query, departure_limits.trigger_rules.as_ref())?;
    grouped::collect(
        query,
        (&rules, &departure_limits.before),
        sources,
        &observations,
        caused_by,
        output,
        removals,
    )?;
    for observed_zone_change in observations {
        let cause = [rule_cause(&observed_zone_change)];
        collect_catalog_triggers(
            query,
            (&rules, &cause, &departure_limits.before),
            sources,
            &observed_zone_change,
            caused_by,
            output,
            removals,
        )?;
        departure_limits.collect(
            query,
            (&rules, &cause),
            &observed_zone_change,
            caused_by,
            output,
            removals,
        )?;
        bind_spell_changes(
            query,
            (&rules, &cause),
            &observed_zone_change,
            caused_by,
            output,
            removals,
        )?;
        for (id, effect, delayed_trigger, consumed) in delayed.iter_mut() {
            if *consumed {
                continue;
            }
            if delayed_trigger.event_kind == super::super::schedule::CREATED_WATCH_SCHEDULE
                || delayed_trigger.event_kind == super::super::schedule::CREATED_NEXT_SCHEDULE
            {
                let fired = created_watch::observe(
                    query,
                    (&rules, &cause),
                    (effect, delayed_trigger),
                    &observed_zone_change,
                    caused_by,
                    output,
                    removals,
                )?;
                if fired
                    && delayed_trigger.event_kind == super::super::schedule::CREATED_NEXT_SCHEDULE
                {
                    *consumed = true;
                    removals.push(MagicEventKind::EffectRemoved {
                        effect: *id,
                        before: Box::new((*effect).clone()),
                    });
                }
                continue;
            }
            if delayed_trigger.event_kind == super::super::schedule::CATALOG_SPELL_CAST_SCHEDULE {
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
                    source,
                )? {
                    continue;
                }
                let next_cast_copy = vizier_content_magic::next_spell_copy::is_payload(
                    query.pack.catalog(),
                    ability,
                );
                let captured = if next_cast_copy {
                    copy_captures(
                        query,
                        ability,
                        (effect, delayed_trigger),
                        &observed_zone_change,
                    )?
                } else {
                    effect.captured.clone()
                };
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: source.clone(),
                    controller,
                    caused_by,
                    captured,
                });
                if next_cast_copy {
                    *consumed = true;
                    removals.push(MagicEventKind::EffectRemoved {
                        effect: *id,
                        before: Box::new((*effect).clone()),
                    });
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
                // A prohibited trigger does not use up the watcher.
                if rules.instances(query, source, ability, &cause) == 0 {
                    continue;
                }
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
                    before: Box::new((*effect).clone()),
                });
            }
        }
    }
    Ok(())
}

/// The emblems that wait for a zone change or a cast (rules 113.6 and 114.4).
/// They are not on the battlefield, so this walks the emblems of the command
/// zone: the work is linear in their number and in their abilities.
fn emblem_sources(
    query: RulesQuery<'_>,
    sources: &mut Vec<observation::TriggerSource>,
) -> Result<(), EngineFault> {
    use super::step_sources::{command_source, command_zone, commanders};
    use vizier_content_magic::TriggerEventKind;
    for id in command_zone(query).chain(commanders(query)) {
        let (controller, definition) =
            command_source(query, id).ok_or(EngineFault::AbilityDefinition)?;
        let abilities = query
            .pack
            .default_face(definition)
            .ok_or(EngineFault::AbilityDefinition)?
            .abilities
            .iter()
            .copied()
            .filter(|ability| {
                query
                    .pack
                    .catalog()
                    .ability(*ability)
                    .is_some_and(|ability| {
                        ability.active_zones.zones.contains(&AbilityZone::Command)
                            && ability.trigger.as_ref().is_some_and(|trigger| {
                                trigger.observes(TriggerEventKind::ZoneChange)
                                    || trigger.observes(TriggerEventKind::SpellCast)
                            })
                    })
            })
            .collect::<Vec<_>>();
        if abilities.is_empty() {
            continue;
        }
        sources.push(observation::TriggerSource {
            address: query.address(),
            reference: ObjectReference::Live(id),
            old_object: id,
            abilities,
            controller,
            last_known: false,
            stack_source: false,
        });
    }
    Ok(())
}

/// The cards in graveyards that wait for a permanent to enter or to leave, or
/// for a card to enter or leave a graveyard (rule 113.6m). The work is linear in
/// the graveyard cards, and only for a pack that has such a card and an event
/// of a permanent or of a graveyard.
fn graveyard_zone_sources(
    query: RulesQuery<'_>,
    batch: &ZoneChangeBatch,
    sources: &mut Vec<observation::TriggerSource>,
) -> Result<(), EngineFault> {
    let index = &query.pack.graveyard_entry_triggers;
    if index.is_empty() {
        return Ok(());
    }
    let game = query.active_game();
    let any_graveyard_card = game.players.values().any(|player| {
        game.regions
            .get(player.regions.graveyard)
            .is_some_and(|region| !region.loose_objects.is_empty())
    });
    if !any_graveyard_card {
        return Ok(());
    }
    let permanent =
        |role: &crate::state::ObjectRole| matches!(role, crate::state::ObjectRole::Permanent(_));
    let is_graveyard = |loc: crate::state::ObjectLocation| {
        loc.container.is_none()
            && game
                .players
                .values()
                .any(|player| player.regions.graveyard == loc.region)
    };
    if !batch.transitions.iter().any(|transition| {
        permanent(&transition.last_known.object.role)
            || is_graveyard(transition.from.location)
            || transition.successors.iter().any(|successor| {
                permanent(&successor.object.role) || is_graveyard(successor.object.location)
            })
    }) {
        return Ok(());
    }
    // Departure triggers look back (rule 603.10a). A newly arrived card
    // was not in the graveyard when the departure happened.
    let arrived = batch
        .transitions
        .iter()
        .flat_map(|transition| &transition.successors)
        .map(|successor| successor.object.id)
        .collect::<BTreeSet<_>>();
    for player in query.players_in_apnap_order_iter() {
        let Some(graveyard_region) = game
            .players
            .get(&player)
            .and_then(|state| game.regions.get(state.regions.graveyard))
        else {
            continue;
        };
        for id in &graveyard_region.loose_objects {
            let Some(abilities) = query
                .object(*id)
                .and_then(|object| object.representation.card_like())
                .and_then(|card| index.get(&card.face.face))
            else {
                continue;
            };
            let mut abilities = abilities.clone();
            if arrived.contains(id) {
                abilities.retain(|ability| {
                    !query
                        .pack
                        .catalog()
                        .ability(*ability)
                        .is_some_and(crate::cardpack::graveyard_departure_observer)
                });
            }
            sources.push(observation::TriggerSource {
                address: query.address(),
                reference: ObjectReference::Live(*id),
                old_object: *id,
                abilities,
                // Its owner controls the ability (rule 113.8).
                controller: query.owner(*id).ok_or(EngineFault::TriggerPlayer)?,
                last_known: false,
                stack_source: false,
            });
        }
    }
    Ok(())
}

/// The player of a zone change controls the object as it enters or as it last
/// existed, discards it, or else owns it (CR 109.4, 603.6d, 603.10a).
fn add_moved_player(
    query: RulesQuery<'_>,
    ability: &vizier_content_magic::AbilityDefinition,
    change: &observation::ObservedZoneChange,
    captured: &mut Vec<TypedValue>,
) -> Result<(), EngineFault> {
    super::super::trigger_event_values::add_event_player(
        query.pack.catalog(),
        ability,
        vizier_content_magic::TriggerEventKind::ZoneChange,
        change
            .controller
            .or_else(|| query.reference_owner(&change.reference)),
        captured,
    )
}

fn emblem(query: RulesQuery<'_>, source: &ObjectReference) -> bool {
    matches!(source, ObjectReference::Live(id)
        if super::step_sources::command_source(query, *id).is_some())
}

fn collect_catalog_triggers(
    query: RulesQuery<'_>,
    (rules, causes, before): (&Rules, &[Cause], &Before),
    sources: &[observation::TriggerSource],
    observed_zone_change: &observation::ObservedZoneChange,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    designations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    for source in sources {
        let mut counted = BTreeSet::new();
        for ability in source
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
            .filter(|ability| {
                !super::super::trigger_once_each_turn::observes_departure(ability)
                    && !grouped::observes(ability)
                    && ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.observes(vizier_content_magic::TriggerEventKind::ZoneChange)
                    })
            })
        {
            if observation::trigger_matches(query, source, ability, observed_zone_change)? {
                // A prohibited trigger does not spend a limit.
                let instances = rules.instances(query, &source.reference, ability, causes);
                if instances == 0 {
                    continue;
                }
                let granted = match before.instances(query, source, ability)? {
                    Some(granted) if counted.insert(ability.id) => granted,
                    Some(_) => continue,
                    None => 1,
                };
                if granted == 0
                    || !super::super::trigger_once_each_turn::event_holds(
                        query,
                        &source.reference,
                        source.controller,
                        ability,
                    )?
                {
                    continue;
                }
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
                    captured: if let Some(measure) = ability.trigger.as_ref().and_then(|trigger| trigger.entry_target_payment()) {
                        // Keep only the public number from this transition. Neither
                        // a second source reference nor a payment history is needed.
                        let amount = observed_zone_change.mana_spent.measure(measure);
                        vec![TypedValue::Integer(amount.into())]
                    } else if ability.trigger.as_ref().is_some_and(|trigger| trigger.captures_discard_cause()) {
                        // Freeze the same resolving controller that satisfied
                        // CausedByOpponent before the cause leaves the stack.
                        vec![TypedValue::Player(super::super::counter_actor::resolving_controller(query)
                            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?)]
                    } else if ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.captures == [vizier_content_magic::TriggerCapture::BattlefieldEntryController]
                            || trigger.captures_discarding_player()
                    }) {
                        vec![TypedValue::Player(observed_zone_change.controller
                            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?)]
                    } else if ability.trigger.as_ref().is_some_and(|trigger| {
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
                            match (observed_zone_change.old_lki, observed_zone_change.from) {
                                (Some(last_known), _) => ObjectReference::LastKnown(last_known),
                                // A token that an effect creates on the
                                // battlefield was no spell before. It answers
                                // for itself that nothing was paid (707.2).
                                (None, None) => observed_zone_change.reference.clone(),
                                (None, Some(_)) => {
                                    return Err(EngineFault::ZoneTriggerMissingMetadata);
                                }
                            }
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
                        } else if let (true, Some(last_known)) = (
                            leaves_graveyard_unseen(observed_zone_change),
                            observed_zone_change.old_lki,
                        ) {
                            // The card is where only its owner can see it, so
                            // the ability reads it as it last existed in the
                            // graveyard (rule 603.10a).
                            ObjectReference::LastKnown(last_known)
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
                        add_moved_player(query, ability, observed_zone_change, &mut captured)?;
                        captured
                    },
                }, count * instances * granted));
            }
        }
        let zone = if source.stack_source {
            AbilityZone::Stack
        } else if emblem(query, &source.reference) {
            AbilityZone::Command
        } else {
            AbilityZone::Battlefield
        };
        let casts = output.len();
        collect_cast_triggers(
            query,
            source,
            zone,
            observed_zone_change,
            caused_by,
            output,
            designations,
        )?;
        rules.apply(query, output, casts, causes);
    }
    if observation::is_spell_cast(observed_zone_change) {
        let casts = output.len();
        mana_spent::collect(query, observed_zone_change, caused_by, output)?;
        rules.apply(query, output, casts, causes);
    }
    if observation::is_spell_cast(observed_zone_change)
        && (!query.pack.graveyard_cast_triggers.is_empty() || !query.pack.exile_triggers.is_empty())
    {
        let casts = output.len();
        collect_graveyard_cast_triggers(
            query,
            observed_zone_change,
            caused_by,
            output,
            designations,
        )?;
        rules.apply(query, output, casts, causes);
    }
    Ok(())
}

/// The face-up cards in exile that wait there for an event, each under its
/// owner's control (rules 108.4a and 406.3). The work is linear in the exiled
/// cards, and only for a pack that has such a card.
fn exile_card_sources(
    query: RulesQuery<'_>,
) -> Result<Vec<observation::TriggerSource>, EngineFault> {
    let index = &query.pack.exile_triggers;
    let mut sources = Vec::new();
    if index.is_empty() {
        return Ok(sources);
    }
    let Some(exile) = query.optional_location(crate::state::ZoneKind::Exile, None) else {
        return Ok(sources);
    };
    for &id in query.objects_in(exile) {
        let Some(abilities) = query
            .object(id)
            .and_then(|object| object.representation.card_like())
            .filter(|card| card.face.face_down.is_none())
            .and_then(|card| index.get(&card.face.face))
        else {
            continue;
        };
        sources.push(observation::TriggerSource {
            address: query.address(),
            reference: ObjectReference::Live(id),
            old_object: id,
            abilities: abilities.clone(),
            controller: query.owner(id).ok_or(EngineFault::TriggerPlayer)?,
            last_known: false,
            stack_source: false,
        });
    }
    Ok(sources)
}

// CR 113.6m and 108.4a. A card that moves itself out of the graveyard
// observes the cast from there, under its owner's control.
fn collect_graveyard_cast_triggers(
    query: RulesQuery<'_>,
    observed: &observation::ObservedZoneChange,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    designations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    for player in query.players_in_apnap_order_iter() {
        let Some(graveyard) =
            query.optional_location(crate::state::ZoneKind::Graveyard, Some(player))
        else {
            continue;
        };
        let cards = query.objects_in(graveyard).iter().filter_map(|&id| {
            let card = query.object(id)?.representation.card_like()?;
            Some((id, card.face.face))
        });
        for (id, abilities) in query.pack.graveyard_cast_sources(cards) {
            let source = observation::TriggerSource {
                address: query.address(),
                reference: ObjectReference::Live(id),
                old_object: id,
                abilities: abilities.to_vec(),
                controller: query.owner(id).ok_or(EngineFault::TriggerPlayer)?,
                last_known: false,
                stack_source: false,
            };
            collect_cast_triggers(
                query,
                &source,
                AbilityZone::Graveyard,
                observed,
                caused_by,
                output,
                designations,
            )?;
        }
    }
    for source in exile_card_sources(query)? {
        collect_cast_triggers(
            query,
            &source,
            AbilityZone::Exile,
            observed,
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
    zone: AbilityZone,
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
    let mut definitions = Vec::new();
    let mut counted = std::collections::BTreeSet::new();
    for ability in source
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .filter(|ability| {
            ability.active_zones.zones.contains(&zone)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::SpellCast))
        })
    {
        // Two static grants of one definition put it in a permanent's list
        // once. Count the instances it has (rule 702.108b). A once-each-turn
        // limit counts every instance in one admission.
        let instances = if zone != AbilityZone::Battlefield {
            1
        } else if !counted.insert(ability.id) {
            0
        } else if super::super::trigger_once_each_turn::spends_as_observed(ability) {
            1
        } else {
            query
                .ability_instance_count(object, ability.id, &source.abilities)
                .map_err(|_| EngineFault::Characteristics)?
        };
        definitions.extend(std::iter::repeat_n(ability, instances));
    }
    for ability in definitions {
        if !observation::spell_cast_matches(
            query,
            ability,
            observed,
            source.controller,
            &source.reference,
        )? || !super::super::trigger_once_each_turn::event_holds(
            query,
            &source.reference,
            source.controller,
            ability,
        )? {
            continue;
        }
        let count = if super::super::trigger_once_each_turn::spends_as_observed(ability) {
            super::super::trigger_once_each_turn::admit(query, object, ability, designations)?
        } else {
            1
        };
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
