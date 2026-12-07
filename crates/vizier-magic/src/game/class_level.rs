//! Typed Class advancement and observations of committed level/draw events.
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
        }
        MagicEventKind::CardsDrawn { cards, .. } => !cards.transitions.is_empty(),
        _ => false,
    }
}

pub(super) fn collect_triggers(
    query: RulesQuery<'_>,
    events: &[CommittedEvent],
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for event in events {
        match &event.kind {
            MagicEventKind::ObjectDesignationsChanged {
                object,
                before,
                after,
            } => {
                let old = crate::state::class_level::designated_level(before);
                let new = crate::state::class_level::designated_level(after);
                if old != new {
                    observe(
                        query,
                        *object,
                        TriggerEventKind::ClassLevel(new),
                        None,
                        None,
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
                let sources = query
                    .optional_location(ZoneKind::Battlefield, None)
                    .into_iter()
                    .flat_map(|location| query.objects_in(location))
                    .copied()
                    .chain(super::triggers::step_sources::emblems(query));
                let total = query
                    .active_game()
                    .players
                    .get(player)
                    .ok_or(EngineFault::TriggerPlayer)?
                    .turn_usage
                    .cards_drawn
                    .get();
                for source in sources {
                    for index in 0..cards.transitions.len() {
                        let remaining = i64::try_from(cards.transitions.len() - index - 1)
                            .map_err(|_| EngineFault::DrawCountOverflow)?;
                        observe(
                            query,
                            source,
                            TriggerEventKind::DrawCard,
                            Some(*player),
                            total.checked_sub(remaining),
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
    draw_ordinal: Option<i64>,
    caused_by: vizier_core::EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(object) = query.object(source) else {
        return Ok(());
    };
    let catalog = query.pack.catalog();
    let current;
    let (controller, zone, abilities) = match (&object.role, &object.representation) {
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
        (
            ObjectRole::Emblem { controller },
            crate::state::Representation::Emblem { definition, .. },
        ) => {
            let face = crate::state::emblem::ability_face(catalog, *definition)
                .ok_or(EngineFault::AbilityDefinition)?;
            (*controller, AbilityZone::Command, face.abilities.as_slice())
        }
        _ => return Ok(()),
    };
    for ability in abilities.iter().filter_map(|id| catalog.ability(*id)) {
        let Some(trigger) = &ability.trigger else {
            continue;
        };
        if !ability.active_zones.zones.contains(&zone) || !trigger.observes(event) {
            continue;
        }
        if trigger.controller_scope == TriggerControllerScope::SourceController
            && player != Some(controller)
        {
            continue;
        }
        if event == TriggerEventKind::DrawCard
            && trigger.controller_scope == TriggerControllerScope::AttachedController
            && !super::draw_trigger_attached_controller::matches(
                trigger.controller_scope,
                query.attached_player(source),
                player,
            )
        {
            continue;
        }
        if !super::draw_ordinal::matches(trigger.observation_condition.as_ref(), draw_ordinal) {
            continue;
        }
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller,
            caused_by,
            captured: Vec::new(),
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "class_level_tests.rs"]
pub(crate) mod tests;
