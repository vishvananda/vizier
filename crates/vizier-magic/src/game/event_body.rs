//! The body that runs in place of a replaced event, such as "If you would
//! lose the game, instead exile this creature" (rule 614.1a).
//!
//! The step that performs the event queues one record in the same batch. The
//! record is a pending trigger whose program is the event body of its ability,
//! so it takes the stack, the codecs and the independent roots of triggered
//! abilities. It differs in three ways: no state-based action is checked and
//! no other ability takes the stack while a record waits, and the engine
//! resolves it without priority.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, DefinitionCatalog, ProgramId, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    MagicEventKind, MagicState, ObjectReference, ObjectRole, PendingTrigger, PendingTriggerOrigin,
    RegionPlacement, StackAbilityKind, TriggerId, TriggerPlacement, TypedValue, ZoneKind,
};

/// A rule of one permanent that replaces an event of its controller.
pub(super) struct BodyRule {
    ability: AbilityDefId,
    program: ProgramId,
    source: ObjectId,
    controller: PlayerId,
}

pub(super) fn is_body(
    catalog: &DefinitionCatalog,
    ability: AbilityDefId,
    program: ProgramId,
) -> bool {
    catalog
        .ability(ability)
        .is_some_and(|definition| definition.programs.event_body == Some(program))
}

pub(super) fn is_body_trigger(catalog: &DefinitionCatalog, trigger: &PendingTrigger) -> bool {
    match &trigger.origin {
        PendingTriggerOrigin::Card {
            ability, program, ..
        } => is_body(catalog, *ability, *program),
        PendingTriggerOrigin::Inherent(_) => false,
    }
}

/// The body ability on the top of the stack. It resolves before anything else
/// happens.
pub(super) fn on_stack(query: RulesQuery<'_>) -> Option<ObjectId> {
    if !query.pack.has_event_bodies() {
        return None;
    }
    let stack = query.location(ZoneKind::Stack, None);
    let top = *query.objects_in(stack).last()?;
    let ObjectRole::StackAbility(ability) = &query.object(top)?.role else {
        return None;
    };
    let triggered = match ability.kind {
        StackAbilityKind::Triggered { .. } => true,
        StackAbilityKind::ReflexiveTriggered { .. } | StackAbilityKind::Activated => false,
    };
    (triggered && is_body(query.pack.catalog(), ability.definition, ability.program)).then_some(top)
}

/// Whether a record still waits or resolves.
pub(super) fn pending(query: RulesQuery<'_>) -> bool {
    if !query.pack.has_event_bodies() {
        return false;
    }
    query
        .active_flow()
        .pending_triggers
        .front()
        .is_some_and(|trigger| is_body_trigger(query.pack.catalog(), trigger))
        || on_stack(query).is_some()
}

/// The rules of permanents of `player` that replace the event that
/// `expected` names with their event body.
pub(super) fn rules(
    query: RulesQuery<'_>,
    player: PlayerId,
    expected: &StaticRestriction,
) -> Result<Vec<BodyRule>, EngineFault> {
    if !query.pack.has_event_bodies() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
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
        let characteristics = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        if characteristics.controller != Some(player) {
            continue;
        }
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|ability| query.pack.catalog().ability(*ability))
        {
            if let Some(program) = ability.programs.event_body
                && query
                    .pack
                    .ability_static_restrictions(ability)
                    .any(|(_, restriction)| restriction == expected)
                && query.static_guard_holds(*source, ability.programs.condition)?
            {
                found.push(BodyRule {
                    ability: ability.id,
                    program,
                    source: *source,
                    controller: player,
                });
            }
        }
    }
    Ok(found)
}

/// The ability of `source` that states the rule `program` with an event body.
pub(super) fn rule_of(
    query: RulesQuery<'_>,
    source: ObjectId,
    program: ProgramId,
) -> Result<Option<BodyRule>, EngineFault> {
    let characteristics = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    let Some(controller) = characteristics.controller else {
        return Ok(None);
    };
    Ok(characteristics
        .abilities
        .iter()
        .filter_map(|ability| query.pack.catalog().ability(*ability))
        .find(|ability| ability.programs.continuous.contains(&program))
        .and_then(|ability| {
            Some(BodyRule {
                ability: ability.id,
                program: ability.programs.event_body?,
                source,
                controller,
            })
        }))
}

/// Queue one record for each rule, ahead of the triggered abilities that
/// wait. `values` are the values of the replaced event.
///
/// The queue change joins one that `mutations` already holds, so the batch
/// states the queue once.
pub(super) fn record(
    query: RulesQuery<'_>,
    mutations: &mut Vec<MagicEventKind>,
    rules: Vec<BodyRule>,
    values: &[TypedValue],
) -> Result<(), EngineFault> {
    if rules.is_empty() {
        return Ok(());
    }
    let game = query.address().game;
    let flow = query.address().flow;
    let index = mutations.iter().position(|mutation| {
        matches!(
            mutation,
            MagicEventKind::PendingTriggersChanged { game: other, flow: of, .. }
                if *other == game && *of == flow
        )
    });
    let index = index.unwrap_or_else(|| {
        let queue = &query.active_flow().pending_triggers;
        mutations.push(MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before: queue.clone(),
            after: queue.clone(),
        });
        mutations.len() - 1
    });
    let Some(MagicEventKind::PendingTriggersChanged { after, .. }) = mutations.get_mut(index)
    else {
        return Err(EngineFault::EventApply);
    };
    if after.len().saturating_add(rules.len()) > super::MAXIMUM_LIVE_ARENA_ENTRIES {
        return Err(EngineFault::Arena);
    }
    let mut next = after
        .iter()
        .map(|trigger| trigger.id.0.saturating_add(1))
        .fold(query.next_trigger().0, u64::max);
    let position = after
        .iter()
        .take_while(|trigger| is_body_trigger(query.pack.catalog(), trigger))
        .count();
    for (position, rule) in (position..).zip(rules) {
        let id = TriggerId(next);
        next = next.checked_add(1).ok_or(EngineFault::Arena)?;
        after.insert(
            position,
            PendingTrigger {
                origin: PendingTriggerOrigin::Card {
                    ability: rule.ability,
                    program: rule.program,
                    source: ObjectReference::Live(rule.source),
                },
                id,
                placement: TriggerPlacement::Waiting,
                controller: rule.controller,
                caused_by: query.next_event(),
                captured: values.to_vec(),
            },
        );
    }
    Ok(())
}

/// Ready the records of the first player in turn order. Their controller
/// orders them, and the records of the next player follow after them.
pub(super) fn begin_pass(query: RulesQuery<'_>) -> Option<MagicEventKind> {
    let catalog = query.pack.catalog();
    let ring = &query.active_game().player_ring;
    let active = query.active_flow().turn.player.id();
    let start = ring
        .iter()
        .position(|player| *player == active)
        .unwrap_or(0);
    let rank = |player: PlayerId| {
        ring.iter()
            .position(|candidate| *candidate == player)
            .map_or(usize::MAX, |index| {
                (index + ring.len() - start) % ring.len()
            })
    };
    let before = &query.active_flow().pending_triggers;
    let first = before
        .iter()
        .filter(|trigger| is_body_trigger(catalog, trigger))
        .map(|trigger| trigger.controller)
        .min_by_key(|player| rank(*player))?;
    let (chosen, others): (Vec<_>, Vec<_>) = before
        .iter()
        .cloned()
        .partition(|trigger| trigger.controller == first && is_body_trigger(catalog, trigger));
    let after = chosen
        .into_iter()
        .map(|mut trigger| {
            trigger.placement = TriggerPlacement::Ready;
            trigger
        })
        .chain(others)
        .collect();
    Some(MagicEventKind::PendingTriggersChanged {
        game: query.address().game,
        flow: query.address().flow,
        before: before.clone(),
        after,
    })
}

/// Whether two records replace the same event, so that only the one that
/// resolves first applies (rule 616.1).
fn same_event(query: RulesQuery<'_>, left: &PendingTrigger, right: &PendingTrigger) -> bool {
    let replaces_loss = |trigger: &PendingTrigger| match &trigger.origin {
        PendingTriggerOrigin::Card { ability, .. } => query
            .pack
            .catalog()
            .ability(*ability)
            .is_some_and(|definition| {
                query
                    .pack
                    .ability_static_restrictions(definition)
                    .any(|(_, rule)| *rule == StaticRestriction::ReplaceGameLossWithBody)
            }),
        PendingTriggerOrigin::Inherent(_) => false,
    };
    left.captured == right.captured && replaces_loss(left) && replaces_loss(right)
}

/// Put the ordered records of one player on the stack.
pub(super) fn place(
    state: &MagicState,
    query: RulesQuery<'_>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let catalog = query.pack.catalog();
    let queue = &query.active_flow().pending_triggers;
    let Some(first) = queue.front() else {
        return Ok(Vec::new());
    };
    let group = queue
        .iter()
        .take_while(|trigger| {
            trigger.placement == first.placement
                && trigger.controller == first.controller
                && is_body_trigger(catalog, trigger)
        })
        .collect::<Vec<_>>();
    // The last record on the stack resolves first.
    let applied = group
        .iter()
        .enumerate()
        .filter(|(index, trigger)| {
            !group[index + 1..]
                .iter()
                .any(|later| same_event(query, trigger, later))
        })
        .map(|(_, trigger)| *trigger)
        .collect::<Vec<_>>();
    let ids = state
        .objects()
        .next_ids_with_limit(applied.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let mut events = vec![MagicEventKind::PendingTriggersChanged {
        game: query.address().game,
        flow: query.address().flow,
        before: queue.clone(),
        after: queue.iter().skip(group.len()).cloned().collect(),
    }];
    for (id, trigger) in ids.into_iter().zip(applied) {
        events.push(MagicEventKind::ObjectCreated {
            object: super::triggers::trigger_object(state, query, id, trigger),
            placement: RegionPlacement::Top,
        });
    }
    Ok(events)
}

/// The most batches that one command commits while records resolve. A body
/// that does not end its own condition would run again and again (rule
/// 104.4b).
pub(super) const MAXIMUM_BATCHES_PER_COMMAND: usize = 64;
