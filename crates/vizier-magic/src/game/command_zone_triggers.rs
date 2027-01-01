//! Observe zone changes and creations at the command event boundary.
use super::super::counter_placement_triggers::Placement;
use super::super::counter_removal_trigger::LastRemoval;
use super::super::triggers::DepartureLimits;
use super::{
    BoundaryContext, CommittedEvent, EngineFault, EventTransaction, MagicEventKind, PlayerId,
};
use crate::state::PerformedKeywordAction;
use vizier_content_magic::TriggerEventKind;

#[cold]
#[inline(never)]
fn collect_rare_boundary_event_triggers(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    state_based_removals: &mut Vec<LastRemoval>,
    observed: usize,
) -> Result<Option<Vec<MagicEventKind>>, EngineFault> {
    if matches!(event.kind, MagicEventKind::DayNightChanged { .. }) {
        super::super::day_night_abilities::collect(
            transaction.state(),
            context.pack,
            context.rules,
            event,
            context.observed_triggers,
        )?;
    }
    if context.pack.has_rooms() {
        super::super::room::collect(
            transaction.state(),
            context.pack,
            context.rules,
            event,
            context.observed_triggers,
        )?;
    }
    if matches!(event.kind, MagicEventKind::EvidenceCollected { .. }) {
        super::super::collect_evidence_triggers::collect(
            transaction.state(),
            context.pack,
            context.rules,
            event,
            context.observed_triggers,
        )?;
    }
    if let MagicEventKind::FaceStateChanged {
        object,
        before,
        after,
    } = &event.kind
        && let Some(change) = face_change(before, after)
    {
        crate::game::triggers::collect_face_triggers(
            transaction.state(),
            context.queries,
            (change, *object),
            event.sequence,
            context.observed_triggers,
        )?;
    }
    if let MagicEventKind::CardSpecialized(change) = &event.kind {
        crate::game::specialize::collect(
            transaction.state(),
            context.queries,
            *change,
            event.sequence,
            context.observed_triggers,
        )?;
    }
    if let MagicEventKind::KeywordActionPerformed {
        action: PerformedKeywordAction::VisitAttraction,
        object: Some(object),
        ..
    } = &event.kind
    {
        crate::game::attraction::collect(
            transaction.state(),
            context.queries,
            *object,
            event.sequence,
            context.observed_triggers,
        )?;
    }
    // Rule 702.140d. The merged permanent keeps its identity and observes
    // with the abilities of all its components (rule 702.140e).
    if let MagicEventKind::ObjectsMerged { target, .. } = &event.kind {
        crate::game::triggers::collect_face_triggers(
            transaction.state(),
            context.queries,
            (TriggerEventKind::Mutates, *target),
            event.sequence,
            context.observed_triggers,
        )?;
    }
    if let MagicEventKind::PermanentChanged {
        object,
        before,
        after,
        ..
    } = &event.kind
        && before.phased_out != after.phased_out
    {
        super::super::phasing_triggers::collect(
            transaction.state(),
            context.queries,
            (*object, after.phased_out),
            event.sequence,
            context.observed_triggers,
        )?;
    }
    if matches!(event.kind, MagicEventKind::ObjectCounterChanged { .. })
        && let Some(removal) = LastRemoval::from_event(event)
    {
        if removal.is_state_based_cancellation(&event.provenance.source) {
            state_based_removals.push(removal);
        } else if let Ok(query) = context.queries.for_flow(
            transaction.state(),
            transaction.state().active_flow_address(),
        ) {
            removal.collect(query, context.observed_triggers)?;
        }
    }
    if let MagicEventKind::DamageDealt(damage) = &event.kind
        && context.pack.damageable_types()[2].is_some()
        && let Ok(query) = context.queries.for_flow(
            transaction.state(),
            transaction.state().active_flow_address(),
        )
    {
        for battle in super::super::battle::defeated_by(query, damage, context.observed_triggers) {
            LastRemoval::by_damage(battle, event.sequence)
                .collect(query, context.observed_triggers)?;
        }
    }
    if matches!(
        &event.kind,
        MagicEventKind::ObjectCounterChanged { kind, .. }
            if *kind == super::super::saga::LORE_COUNTER
    ) || matches!(
        &event.kind,
        MagicEventKind::ObjectCreated { object, .. } if !object.counters.is_empty()
    ) || matches!(
        &event.kind,
        MagicEventKind::ZoneChanged(batch)
            if batch.transitions.iter().any(|t| {
                t.successors.iter().any(|s| !s.object.counters.is_empty())
            })
    ) {
        super::super::saga::collect_triggers(
            transaction.state(),
            context.queries,
            event,
            context.observed_triggers,
        )?;
    }
    if matches!(event.kind, MagicEventKind::DungeonProgressChanged { .. }) {
        let mut events = super::super::dungeon::room_trigger_events(
            transaction.state(),
            context.queries,
            event,
        )?;
        collect_player_actions(transaction, context, event, &mut events)?;
        apply_trigger_rules(transaction, context, event, observed)?;
        return Ok(Some(events));
    }
    if (context.pack.has_class_or_monstrosity_triggers()
        && matches!(event.kind, MagicEventKind::ObjectDesignationsChanged { .. })
        && super::super::class_level::observes_event(&event.kind))
        || (context.pack.has_draw_card_triggers()
            && matches!(
                event.kind,
                MagicEventKind::CardsDrawn { .. } | MagicEventKind::TurnUsageChanged { .. }
            ))
    {
        super::super::class_level::collect_triggers(
            super::super::query::RulesQuery::new(transaction.state(), context.pack, context.rules),
            std::slice::from_ref(event),
            &mut context.opened_draw_step,
            context.observed_triggers,
        )?;
    }
    Ok(None)
}

#[cold]
#[inline(never)]
fn collect_damage_counter_removals(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    removals: &[Placement],
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    crate::game::counter_placement_triggers::collect_damage_removals(
        transaction.state(),
        context.queries,
        context.pack,
        event.sequence,
        removals,
        context.observed_triggers,
        events,
    )
}

fn may_have_rare_boundary_triggers(context: &BoundaryContext<'_>, event: &CommittedEvent) -> bool {
    match &event.kind {
        MagicEventKind::RoomFullyUnlocked { .. } => context.pack.has_rooms(),
        MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::KeywordActionPerformed {
            action: PerformedKeywordAction::VisitAttraction,
            object: Some(_),
            ..
        } => true,
        MagicEventKind::PermanentChanged { before, after, .. } => {
            before.phased_out != after.phased_out
        }
        MagicEventKind::DamageDealt(_) => context.pack.damageable_types()[2].is_some(),
        MagicEventKind::ObjectCreated { object, .. } => !object.counters.is_empty(),
        MagicEventKind::ZoneChanged(batch) => batch
            .transitions
            .iter()
            .any(|t| t.successors.iter().any(|s| !s.object.counters.is_empty())),
        MagicEventKind::ObjectDesignationsChanged { .. } => {
            context.pack.has_class_or_monstrosity_triggers()
        }
        MagicEventKind::CardsDrawn { .. } | MagicEventKind::TurnUsageChanged { .. } => {
            context.pack.has_draw_card_triggers()
        }
        _ => false,
    }
}

#[inline(never)]
pub(super) fn collect_boundary_zone_triggers(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    state_based_removals: &mut Vec<LastRemoval>,
    departure_limits: &mut DepartureLimits,
    observed: usize,
    // The counters that the damage of this event removed.
    removals: &[Placement],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if may_have_rare_boundary_triggers(context, event)
        && let Some(events) = collect_rare_boundary_event_triggers(
            transaction,
            context,
            event,
            state_based_removals,
            observed,
        )?
    {
        return Ok(events);
    }
    // The zone collectors apply the rules to their own triggers, member by
    // member.
    apply_trigger_rules(transaction, context, event, observed)?;
    let mut events = if let Some((batch, drawing_player)) = zone_trigger_input(&event.kind) {
        crate::game::triggers::collect_zone_triggers(
            transaction.state(),
            context.queries,
            batch,
            event.sequence,
            drawing_player,
            context.observed_triggers,
            departure_limits,
        )?
    } else if let MagicEventKind::ObjectCreated { object, .. } = &event.kind {
        context.creations.observe(
            transaction.state(),
            context.pack,
            context.rules,
            (object.id, event.sequence),
            context.observed_triggers,
        )?
    } else {
        Vec::new()
    };
    let collected = context.observed_triggers.len();
    if let MagicEventKind::EffectCreated(effect) = &event.kind
        && context.pack.reads_exile_record()
        && matches!(&effect.kind, crate::state::EffectKind::Query(rule)
            if rule.query == crate::game::graveyard_spell_permission::USED_GRAVEYARD_GRANT)
    {
        super::super::play_grant_use::collect_static(
            context.queries.query(transaction.state()),
            event,
            effect,
            context.observed_triggers,
        )?;
    }
    collect_player_actions(transaction, context, event, &mut events)?;
    if !removals.is_empty() {
        collect_damage_counter_removals(transaction, context, event, removals, &mut events)?;
    }
    apply_trigger_rules(transaction, context, event, collected)?;
    Ok(events)
}

/// The trigger event of a change of a permanent's face. Turning face up is not
/// transforming (rule 701.27), and flipping is neither (rule 710).
fn face_change(
    before: &crate::state::FaceState,
    after: &crate::state::FaceState,
) -> Option<TriggerEventKind> {
    use crate::state::FaceOrientation::Flipped;
    if before.face_down.is_some() {
        return after
            .face_down
            .is_none()
            .then_some(TriggerEventKind::TurnsFaceUp);
    }
    (after.face_down.is_none()
        && before.face != after.face
        && before.orientation != Flipped
        && after.orientation != Flipped)
        .then_some(TriggerEventKind::Transforms)
}

/// The rules about how often abilities trigger, for the triggers from `from`
/// that no zone change member caused.
fn apply_trigger_rules(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    from: usize,
) -> Result<(), EngineFault> {
    if !context.pack.has_trigger_rules() || context.observed_triggers.len() <= from {
        return Ok(());
    }
    apply_trigger_rules_slow(transaction, context, event, from)
}

#[cold]
#[inline(never)]
fn apply_trigger_rules_slow(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    from: usize,
) -> Result<(), EngineFault> {
    let state = transaction.state();
    let query = context
        .queries
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    let cause = crate::game::trigger_rule::Cause::of_event(&event.kind);
    crate::game::trigger_rule::apply_caused(
        query,
        context.observed_triggers,
        from,
        cause.as_slice(),
    )
}

fn collect_player_actions(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    writes: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let is_keyword_action = matches!(event.kind, MagicEventKind::KeywordActionPerformed { .. });
    let watches_player_actions = is_keyword_action
        || context.pack.watches_any_player_action()
        || context.pack.watches_object_acts()
        || context.pack.watches_counter_placement()
        || (context.pack.has_planes_or_schemes()
            && matches!(event.kind, MagicEventKind::ZoneChanged(_)));
    if !watches_player_actions {
        return Ok(());
    }
    collect_player_actions_slow(transaction, context, event, writes)
}

#[cold]
#[inline(never)]
fn collect_player_actions_slow(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    writes: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if matches!(
        event.kind,
        MagicEventKind::KeywordActionPerformed {
            action: PerformedKeywordAction::UsePlayPermission,
            object: Some(_),
            ..
        }
    ) {
        super::super::play_grant_use::collect(
            transaction.state(),
            context.queries,
            event,
            context.observed_triggers,
        )?;
    }
    if event.provenance.source != crate::state::RulesSource::Rule(super::super::puzzle::SETUP_RULE)
    {
        if context.pack.watches_any_player_action()
            || (context.pack.has_planes_or_schemes()
                && matches!(event.kind, MagicEventKind::ZoneChanged(_)))
            || matches!(event.kind, MagicEventKind::KeywordActionPerformed { .. })
        {
            super::super::player_action_triggers::collect(
                transaction.state(),
                context.queries,
                context.pack,
                event,
                context.observed_triggers,
                writes,
            )?;
        }
        if context.pack.watches_object_acts() {
            super::super::object_act_triggers::collect(
                transaction.state(),
                context.queries,
                context.pack,
                event,
                context.observed_triggers,
                writes,
            )?;
        }
        if context.pack.watches_counter_placement() {
            crate::game::counter_placement_triggers::collect(
                transaction.state(),
                context.queries,
                context.pack,
                event,
                context.observed_triggers,
                writes,
            )?;
        }
    }
    Ok(())
}

/// CR 603.10 checks these abilities after the entire state-based batch. Both
/// counter deductions are visible, and departed permanents cannot observe it.
pub(super) fn collect_state_based_counter_removals(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    removals: Vec<LastRemoval>,
) -> Result<(), EngineFault> {
    if !removals.is_empty()
        && let Ok(query) = context.queries.for_flow(
            transaction.state(),
            transaction.state().active_flow_address(),
        )
    {
        let from = context.observed_triggers.len();
        for removal in removals {
            removal.collect(query, context.observed_triggers)?;
        }
        crate::game::trigger_rule::apply_uncaused(query, context.observed_triggers, from)?;
    }
    Ok(())
}

pub(super) fn snapshot_departure_limits(
    transaction: &EventTransaction<'_>,
    context: &BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<DepartureLimits, EngineFault> {
    use crate::state::battlefield_trigger_bits as tb;
    match zone_trigger_input(&event.kind) {
        Some((batch, _)) => {
            if !transaction.validates_indexes()
                && !crate::state::verifying_memos()
                && ((transaction.state().has_static_free_battlefield(
                    batch.game,
                    context.pack.catalog(),
                    context.rules,
                ) && transaction
                    .state()
                    .battlefield_trigger_mask(batch.game, context.pack.catalog(), context.rules)
                    .is_some_and(|mask| mask & (tb::ZONE_CHANGE | tb::OTHER) == 0))
                    || (!context.pack.has_trigger_rules()
                        && transaction.state().has_stable_battlefield(
                            batch.game,
                            context.pack.catalog(),
                            context.rules,
                        )))
            {
                return Ok(DepartureLimits::default());
            }
            DepartureLimits::snapshot(transaction.state(), context.queries, batch)
        }
        None => Ok(DepartureLimits::default()),
    }
}

fn zone_trigger_input(
    kind: &MagicEventKind,
) -> Option<(&crate::state::ZoneChangeBatch, Option<PlayerId>)> {
    match kind {
        MagicEventKind::ZoneChanged(batch) => Some((batch, None)),
        MagicEventKind::CardsDrawn { cards, player, .. } => Some((cards, Some(*player))),
        _ => None,
    }
}
