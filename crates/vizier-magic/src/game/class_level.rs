//! Class advancement and triggers for committed designation changes and draws.
use super::{EngineFault, query::RulesQuery, triggers::ObservedTrigger};
use crate::state::{
    CLASS_LEVEL_DESIGNATION, CommittedEvent, DesignationOccurrenceId, DesignationState, Duration,
    MagicEventKind, ObjectReference, ObjectRole, RulesSource, TargetRef, TypedValue, ZoneKind,
};
use vizier_content_magic::{AbilityZone, TriggerControllerScope, TriggerEventKind};

pub(super) fn mutation<'a>(
    query: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    level: u32,
) -> Option<MagicEventKind> {
    let query = query.into();
    let TargetRef::Object(id) = target else {
        return None;
    };
    let object = query.object(*id)?;
    if !matches!(object.role, ObjectRole::Permanent(_)) {
        return None;
    }
    // A Class level is established by CR 716, rather than a continuous effect
    // from a live object. Its last-known record must remain valid after departure.
    let source = RulesSource::Rule(crate::state::RuleTag(716));
    let before = object.designations.clone();
    let mut after = before.clone();
    if let Some(value) = after
        .make_vec_mut()
        .iter_mut()
        .find(|value| value.kind == CLASS_LEVEL_DESIGNATION)
    {
        value.value = TypedValue::Integer(i64::from(level).into());
        value.source = source;
    } else {
        let mut occurrence = DesignationOccurrenceId(query.next_transaction().0);
        while after.iter().any(|value| value.id == occurrence) {
            occurrence.0 = occurrence.0.wrapping_add(1);
        }
        after.push(DesignationState {
            id: occurrence,
            kind: CLASS_LEVEL_DESIGNATION,
            slot: 0,
            value: TypedValue::Integer(i64::from(level).into()),
            source,
            created_at: query.next_timestamp(),
            duration: Duration::Permanent,
        });
    }
    Some(MagicEventKind::ObjectDesignationsChanged {
        object: *id,
        before,
        after,
    })
}

pub(super) fn observes_event(kind: &MagicEventKind) -> bool {
    match kind {
        MagicEventKind::ObjectDesignationsChanged { before, after, .. } => {
            crate::state::class_level::designated_level(before)
                != crate::state::class_level::designated_level(after)
                || super::monstrosity::acquired(before, after).is_some()
        }
        MagicEventKind::CardsDrawn { cards, .. } => !cards.transitions.is_empty(),
        _ => false,
    }
}

/// `opened` names the player whose running draw step the next draw opens. The
/// usage record that says so is committed just before the draw, and each call
/// reads one event, so the caller keeps the name between them.
pub(super) fn collect_triggers(
    query: RulesQuery<'_>,
    events: &[CommittedEvent],
    opened: &mut Option<vizier_core::PlayerId>,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for event in events {
        match &event.kind {
            MagicEventKind::TurnUsageChanged {
                game,
                player,
                before,
                after,
            } if *game == query.address().game
                && !before.drew_in_draw_step
                && after.drew_in_draw_step =>
            {
                *opened = Some(*player);
            }
            MagicEventKind::ObjectDesignationsChanged {
                object,
                before,
                after,
            } => {
                if let Some(x) = super::monstrosity::acquired(before, after) {
                    let first = output.len();
                    observe(
                        query,
                        *object,
                        TriggerEventKind::BecomesMonstrous,
                        None,
                        (None, false),
                        event.sequence,
                        output,
                    )?;
                    super::monstrosity::store_x(x, &mut output[first..]);
                }
                let old = crate::state::class_level::designated_level(before);
                let new = crate::state::class_level::designated_level(after);
                if old != new {
                    observe(
                        query,
                        *object,
                        TriggerEventKind::ClassLevel(new),
                        None,
                        (None, false),
                        event.sequence,
                        output,
                    )?;
                }
            }
            MagicEventKind::CardsDrawn {
                game,
                player,
                cards,
            } if *game == query.address().game => {
                if !query.pack.has_draw_card_triggers() {
                    let _ = opened.take_if(|drawer| drawer == player);
                    continue;
                }
                let sources = query
                    .optional_location(ZoneKind::Battlefield, None)
                    .into_iter()
                    .flat_map(|location| query.battlefield_ability_sources(location))
                    .copied()
                    .chain(super::triggers::step_sources::command_zone(query));
                let total = query
                    .active_game()
                    .players
                    .get(player)
                    .ok_or(EngineFault::TriggerPlayer)?
                    .turn_usage
                    .cards_drawn
                    .get();
                let opens = opened.take_if(|drawer| drawer == player).is_some();
                // The ordinal of each card of this draw among the draws of
                // the turn, and whether it is the first of a draw step.
                let draws = (0..cards.transitions.len())
                    .map(|index| {
                        i64::try_from(cards.transitions.len() - index - 1)
                            .map(|remaining| (total.checked_sub(remaining), opens && index == 0))
                            .map_err(|_| EngineFault::DrawCountOverflow)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                for source in sources {
                    for &draw in &draws {
                        observe(
                            query,
                            source,
                            TriggerEventKind::DrawCard,
                            Some(*player),
                            draw,
                            event.sequence,
                            output,
                        )?;
                    }
                }
                // Cards in graveyards observe draws too (rule 113.6k).
                // Work: the graveyard watchers times the cards drawn.
                for watcher in
                    super::graveyard_watchers::watching(query, TriggerEventKind::DrawCard)?
                {
                    for &draw in &draws {
                        observe_ability(
                            query,
                            watcher.ability,
                            (watcher.object, watcher.controller, AbilityZone::Graveyard),
                            (TriggerEventKind::DrawCard, Some(*player), draw),
                            event.sequence,
                            output,
                        )?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn observe(
    query: RulesQuery<'_>,
    source: vizier_core::ObjectId,
    event: TriggerEventKind,
    player: Option<vizier_core::PlayerId>,
    draw: (Option<i64>, bool),
    caused_by: vizier_core::EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(object) = query.object(source) else {
        return Ok(());
    };
    let catalog = query.pack.catalog();
    let current;
    let (controller, zone, listed) = match (&object.role, &object.representation) {
        (ObjectRole::Permanent(permanent), _) if !permanent.phased_out => {
            current = query
                .current_characteristics_shared(source)
                .map_err(|_| EngineFault::Characteristics)?;
            (
                current.controller.ok_or(EngineFault::TriggerPlayer)?,
                AbilityZone::Battlefield,
                current.abilities.as_slice(),
            )
        }
        _ => {
            let Some((controller, definition)) = super::variant_deck::command_source(query, source)
            else {
                return Ok(());
            };
            let face = query
                .pack
                .default_face(definition)
                .ok_or(EngineFault::AbilityDefinition)?;
            (controller, AbilityZone::Command, face.abilities.as_slice())
        }
    };
    let observes = |ability: &vizier_content_magic::AbilityDefinition| {
        ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.observes(event))
    };
    // An emblem has only its printed abilities.
    let abilities: Vec<&vizier_content_magic::AbilityDefinition> = if zone == AbilityZone::Command {
        listed
            .iter()
            .filter_map(|id| catalog.ability(*id))
            .filter(|ability| observes(ability))
            .collect()
    } else {
        query
            .ability_instances(source, listed, observes)
            .map_err(|_| EngineFault::Characteristics)?
    };
    for ability in abilities {
        observe_ability(
            query,
            ability,
            (source, controller, zone),
            (event, player, draw),
            caused_by,
            output,
        )?;
    }
    Ok(())
}

/// Test one ability of one source in the zone where it observes.
fn observe_ability(
    query: RulesQuery<'_>,
    ability: &vizier_content_magic::AbilityDefinition,
    (source, controller, zone): (vizier_core::ObjectId, vizier_core::PlayerId, AbilityZone),
    (event, player, draw): (
        TriggerEventKind,
        Option<vizier_core::PlayerId>,
        (Option<i64>, bool),
    ),
    caused_by: vizier_core::EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let catalog = query.pack.catalog();
    let Some(trigger) = &ability.trigger else {
        return Ok(());
    };
    if !ability.active_zones.zones.contains(&zone) {
        return Ok(());
    }
    if trigger.controller_scope == TriggerControllerScope::SourceController
        && player != Some(controller)
    {
        return Ok(());
    }
    if event == TriggerEventKind::DrawCard
        && trigger.controller_scope == TriggerControllerScope::OpponentOfSourceController
        && !player.is_some_and(|drawer| query.players_are_opponents(controller, drawer))
    {
        return Ok(());
    }
    if event == TriggerEventKind::DrawCard
        && trigger.controller_scope == TriggerControllerScope::AttachedController
        && !super::draw_trigger_attached_controller::matches(
            trigger.controller_scope,
            query.attached_player(source),
            player,
        )
    {
        return Ok(());
    }
    if !super::draw_ordinal::matches(trigger.observation_condition.as_ref(), draw.0, draw.1) {
        return Ok(());
    }
    let mut captured = if trigger.captures == [vizier_content_magic::TriggerCapture::DrawingPlayer]
    {
        vec![TypedValue::Player(
            player.ok_or(EngineFault::TriggerPlayer)?,
        )]
    } else {
        Vec::new()
    };
    super::trigger_event_values::add_event_player(catalog, ability, event, player, &mut captured)?;
    output.push(ObservedTrigger {
        address: query.address(),
        ability: ability.clone(),
        source: ObjectReference::Live(source),
        controller,
        caused_by,
        captured,
    });
    Ok(())
}

#[cfg(test)]
#[path = "class_level_tests.rs"]
pub(crate) mod tests;
