//! Shared shuffle and opening-hand preparation for the selected game instance.

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, CommittedEvent, EventProvenance, EventTransaction, MagicEventKind, MagicState,
    ObjectRole, RegionPlacement, RuleTag, RulesSource, VisibilityScope, ZoneChangeContext,
    ZoneChangeRequest, ZoneKind, propose_zone_changes,
};

/// Prepare one simultaneous deal without changing the live engine or checking
/// state-based actions. Short draws remain recorded until setup finishes.
pub(super) fn prepare(
    engine: &MagicEngine,
    players: &[PlayerId],
    hand_size: usize,
    ante: bool,
    selected: Option<(PlayerId, ObjectId)>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut state = engine.state.clone();
    let mut transaction = EventTransaction::new(
        &mut state,
        super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut events = Vec::new();
    append_selected(
        &mut transaction,
        &mut events,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &players.iter().map(|p| (*p, hand_size)).collect::<Vec<_>>(),
        ante,
        selected,
    )?;
    Ok(events)
}

pub(super) fn append_hands(
    transaction: &mut EventTransaction<'_>,
    events: &mut Vec<MagicEventKind>,
    zone_context: &ZoneChangeContext<'_>,
    hands: &[(PlayerId, usize)],
    ante: bool,
) -> Result<(), EngineFault> {
    append_selected(transaction, events, zone_context, hands, ante, None)
}

fn append_selected(
    transaction: &mut EventTransaction<'_>,
    events: &mut Vec<MagicEventKind>,
    zone_context: &ZoneChangeContext<'_>,
    hands: &[(PlayerId, usize)],
    ante: bool,
    selected: Option<(PlayerId, ObjectId)>,
) -> Result<(), EngineFault> {
    let players = hands.iter().map(|(player, _)| *player).collect::<Vec<_>>();
    if players.iter().copied().collect::<BTreeSet<_>>().len() != players.len()
        || players.iter().any(|player| {
            !transaction
                .state()
                .active_instance()
                .players
                .contains_key(player)
        })
    {
        return Err(EngineFault::DrawPlayer);
    }
    for player in &players {
        let event = super::shuffle::library_event(transaction.state(), *player)?;
        stage(transaction, events, event, RuleTag(103))?;
    }
    if ante && let Some(event) = ante_event(transaction.state(), zone_context, &players, selected)?
    {
        stage(transaction, events, event, RuleTag(103))?;
    }
    let (opening, failures) = deal_events(transaction.state(), zone_context, hands)?;
    if let Some(event) = opening {
        stage(transaction, events, event, RuleTag(103))?;
    }
    for event in failures {
        stage(transaction, events, event, RuleTag(103))?;
    }
    Ok(())
}

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    events: &mut Vec<MagicEventKind>,
    kind: MagicEventKind,
    rule: RuleTag,
) -> Result<(), EngineFault> {
    let state = transaction.state();
    let event = CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(rule),
            cause: CauseRef::Rule(rule),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: VisibilityScope::Private,
        kind,
    };
    transaction
        .stage(&event)
        .map_err(|_| EngineFault::EventApply)?;
    events.push(event.kind);
    Ok(())
}

fn ante_event(
    state: &MagicState,
    zone_context: &ZoneChangeContext<'_>,
    players: &[PlayerId],
    selected: Option<(PlayerId, ObjectId)>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let context = state
        .active_flow_context()
        .map_err(|_| EngineFault::EventApply)?;
    let ante = context
        .location(ZoneKind::Ante, None)
        .ok_or(EngineFault::ZoneChange)?;
    let mut requests = Vec::new();
    for player in players {
        let library = context
            .location(ZoneKind::Library, Some(*player))
            .ok_or(EngineFault::DrawPlayer)?;
        let objects = context.objects_in(library).ok_or(EngineFault::ZoneChange)?;
        // A subgame can begin with an empty library. Record the short opening
        // draw below; having no card to ante does not abort setup.
        let chosen = if let Some((_, object)) = selected.filter(|(owner, _)| owner == player) {
            if !objects.contains(&object) {
                return Err(EngineFault::ZoneChange);
            }
            Some(object)
        } else {
            objects.last().copied()
        };
        if let Some(object) = chosen {
            requests.push(ZoneChangeRequest::move_to(
                object,
                state.active_game_id(),
                ante,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ));
        }
    }
    if requests.is_empty() {
        Ok(None)
    } else {
        zone_event_with_context(state, zone_context, &requests).map(Some)
    }
}

pub(super) fn deal_events(
    state: &MagicState,
    zone_context: &ZoneChangeContext<'_>,
    hands: &[(PlayerId, usize)],
) -> Result<(Option<MagicEventKind>, Vec<MagicEventKind>), EngineFault> {
    let context = state
        .active_flow_context()
        .map_err(|_| EngineFault::EventApply)?;
    let mut requests = Vec::new();
    let mut failures = Vec::new();
    for (player, hand_size) in hands {
        let library = context
            .location(ZoneKind::Library, Some(*player))
            .ok_or(EngineFault::DrawPlayer)?;
        let hand = context
            .location(ZoneKind::Hand, Some(*player))
            .ok_or(EngineFault::DrawPlayer)?;
        let objects = context.objects_in(library).ok_or(EngineFault::DrawPlayer)?;
        let count = (*hand_size).min(objects.len());
        requests.extend(
            objects[objects.len() - count..]
                .iter()
                .copied()
                .map(|object| {
                    ZoneChangeRequest::move_to(
                        object,
                        state.active_game_id(),
                        hand,
                        RegionPlacement::Top,
                        ObjectRole::ZoneCard,
                    )
                }),
        );
        if count < *hand_size {
            let missing =
                u32::try_from(hand_size - count).map_err(|_| EngineFault::DrawCountOverflow)?;
            let before = state
                .active_instance()
                .players
                .get(player)
                .ok_or(EngineFault::DrawPlayer)?
                .failed_draw_attempts;
            failures.push(MagicEventKind::FailedDrawAttemptsChanged {
                game: state.active_game_id(),
                player: *player,
                before,
                after: before
                    .checked_add(missing)
                    .ok_or(EngineFault::DrawCountOverflow)?,
            });
        }
    }
    let opening = if requests.is_empty() {
        None
    } else {
        Some(zone_event_with_context(state, zone_context, &requests)?)
    };
    Ok((opening, failures))
}

pub(super) fn zone_event(
    state: &MagicState,
    engine: &MagicEngine,
    requests: &[ZoneChangeRequest],
) -> Result<MagicEventKind, EngineFault> {
    zone_event_with_context(
        state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        requests,
    )
}

pub(super) fn zone_event_with_context(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    requests: &[ZoneChangeRequest],
) -> Result<MagicEventKind, EngineFault> {
    propose_zone_changes(state, context, requests)
        .map(MagicEventKind::ZoneChanged)
        .map_err(|_| EngineFault::ZoneChange)
}
