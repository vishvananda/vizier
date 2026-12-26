use std::collections::VecDeque;

use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::actions::{TargetOfferBindings, target_groups_have_completion};
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use crate::CardPack;
use crate::state::{
    MagicEventKind, MagicState, ObjectRole, PendingTrigger, PriorityState, RegionPlacement,
    StackAbilityKind, StackAbilityState, TriggerId, TriggerPlacement,
};

pub(super) fn queue(state: &MagicState) -> &VecDeque<PendingTrigger> {
    let game = super::query::active_game(state);
    &game
        .flows
        .get(super::query::active_flow_id(state))
        .expect("flow")
        .pending_triggers
}

pub(super) fn queue_event(state: &MagicState, after: VecDeque<PendingTrigger>) -> MagicEventKind {
    MagicEventKind::PendingTriggersChanged {
        game: state.active_game_id(),
        flow: super::query::active_flow_id(state),
        before: queue(state).clone(),
        after,
    }
}

pub(super) fn priority_recipient(state: &MagicState) -> Option<PlayerId> {
    let game = super::query::active_game(state);
    match game
        .flows
        .get(super::query::active_flow_id(state))?
        .priority
    {
        PriorityState::Window { holder, .. } | PriorityState::TriggerPlacement { holder } => {
            Some(holder)
        }
        PriorityState::Unavailable => None,
    }
}

pub(super) fn is_pending_target(state: &MagicState, pack: &CardPack, object: ObjectId) -> bool {
    state.objects().get(object).is_some_and(|object| {
        let ObjectRole::StackAbility(ability) = &object.role else {
            return false;
        };
        ability.choices.target_groups.is_empty() && takes_targets_after_placement(pack, ability)
    })
}

/// A triggered ability is put on the stack before its targets are chosen.
pub(super) fn takes_targets_after_placement(pack: &CardPack, ability: &StackAbilityState) -> bool {
    matches!(
        ability.kind,
        StackAbilityKind::Triggered { .. } | StackAbilityKind::ReflexiveTriggered { .. }
    ) && pack
        .catalog()
        .ability(ability.definition)
        .is_some_and(|definition| {
            let targets = super::triggers::selected_mode_targets(definition, &ability.choices)
                .unwrap_or(&definition.targets);
            definition.trigger.is_some() && !targets.is_empty()
        })
}

/// Whether a mode that this ability gets on the stack is one that its
/// controller chose: none is drawn at random or chosen by an opponent.
pub(super) fn controller_chooses_modes(pack: &CardPack, ability: &StackAbilityState) -> bool {
    pack.catalog()
        .ability(ability.definition)
        .and_then(|definition| definition.mode_choice.as_ref())
        .is_some_and(|choice| match choice.chooser {
            vizier_content_magic::ModeChooser::Controller => true,
            vizier_content_magic::ModeChooser::Opponent
            | vizier_content_magic::ModeChooser::Random => false,
        })
}

pub(super) fn pending_target(state: &MagicState, pack: &CardPack) -> Option<ObjectId> {
    super::query::objects_in(
        state,
        super::query::location(state, crate::state::ZoneKind::Stack, None),
    )
    .iter()
    .copied()
    .find(|object| is_pending_target(state, pack, *object))
}

/// A ready controller group must receive a full permutation before it creates objects.
pub(super) fn order_candidates(state: &MagicState) -> Option<(PlayerId, Vec<TriggerId>)> {
    vizier_engine::trigger::order_candidates(queue(state))
}

pub(super) fn ordered_event(
    state: &MagicState,
    player: PlayerId,
    order: &[TriggerId],
) -> Option<MagicEventKind> {
    let after = vizier_engine::trigger::ordered(queue(state), player, order)?;
    Some(queue_event(state, after))
}

fn begin_pass(query: RulesQuery<'_>) -> MagicEventKind {
    let ring = &query.active_game().player_ring;
    let before = &query.active_flow().pending_triggers;
    let mut after = before.clone();
    vizier_engine::trigger::begin_pass(&mut after, ring, query.active_flow().turn.player.id());
    MagicEventKind::PendingTriggersChanged {
        game: query.address().game,
        flow: query.address().flow,
        before: before.clone(),
        after,
    }
}

/// Return one placement increment. The boundary stages it before asking again.
/// Batch untargeted prefixes so a large trigger group does not clone its queue per object.
pub(super) fn next_events(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let pack = queries.pack;
    let query = queries.query(state);
    if matches!(state.status, crate::state::MatchStatus::Ended { .. })
        || query.active_flow().stack.resolving.is_some()
        // An event body on the stack resolves before anything joins it.
        || super::event_body::on_stack(query).is_some()
    {
        return Ok(Vec::new());
    }
    if let Some(object) = pending_target(state, pack) {
        return incomplete_target_events(state, queries, object);
    }
    let queued = queue(state);
    let Some(first) = queued.front() else {
        return Ok(Vec::new());
    };
    if first.placement == TriggerPlacement::Waiting {
        if queued
            .iter()
            .any(|value| value.placement != TriggerPlacement::Waiting)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        return Ok(vec![
            super::event_body::begin_pass(query).unwrap_or_else(|| begin_pass(query)),
        ]);
    }
    if order_candidates(state).is_some() {
        return Ok(Vec::new());
    }
    if super::event_body::is_body_trigger(pack.catalog(), first) {
        return super::event_body::place(state, query);
    }
    let mut count = 0;
    for trigger in queued {
        if trigger.placement != first.placement || trigger.controller != first.controller {
            break;
        }
        let crate::state::PendingTriggerOrigin::Card {
            ability: definition,
            ..
        } = &trigger.origin
        else {
            count += 1;
            continue;
        };
        let ability = pack
            .catalog()
            .ability(*definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        // A modal trigger is placed by itself, so that one of which no mode
        // can be chosen is never put on the stack.
        if !ability.targets.is_empty() || ability.announcement_mode_choice().is_some() {
            break;
        }
        count += 1;
    }
    if count == 0 {
        let crate::state::PendingTriggerOrigin::Card {
            ability: definition,
            source,
            ..
        } = &first.origin
        else {
            return Err(EngineFault::AbilityDefinition);
        };
        let ability = pack
            .catalog()
            .ability(*definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        queries.require_target_regions(state, &ability.targets, first.controller)?;
        if let Some(choice) = ability.announcement_mode_choice() {
            for mode in &choice.modes {
                queries.require_target_regions(state, &mode.targets, first.controller)?;
            }
        }
        let groups = query.legal_target_groups_for_ability(
            ability,
            first.controller,
            source,
            TargetOfferBindings {
                observation: super::query::TargetObservation::for_ability(
                    ability,
                    &first.captured,
                    query.active_flow().combat.as_ref(),
                ),
                variables: None,
                modes: None,
                choices: None,
                source_colors: None,
            },
        );
        // Rules 603.3c, 603.3d and 700.2b.
        if !target_groups_have_completion(&groups)
            || !super::modes_chosen::trigger_can_choose(
                query,
                ability,
                first.controller,
                source,
                &first.captured,
            )
        {
            let mut after = queued.clone();
            after.pop_front();
            return Ok(vec![queue_event(state, after)]);
        }
        count = 1;
    }
    let ids = state
        .objects()
        .next_ids_with_limit(count, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let mut events = vec![queue_event(
        state,
        queued.iter().skip(count).cloned().collect(),
    )];
    for (id, trigger) in ids.into_iter().zip(queued.iter()) {
        events.push(MagicEventKind::ObjectCreated {
            object: Box::new(super::triggers::trigger_object(state, query, id, trigger)),
            placement: RegionPlacement::Top,
        });
    }
    Ok(events)
}

fn incomplete_target_events(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    object: ObjectId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = queries.query(state);
    let Some(ObjectRole::StackAbility(ability)) = query.object(object).map(|v| &v.role) else {
        return Err(EngineFault::StackObject);
    };
    let definition = query
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    queries.require_target_regions(
        state,
        super::triggers::selected_mode_targets(definition, &ability.choices)
            .unwrap_or(&definition.targets),
        ability.controller,
    )?;
    let groups = query.legal_target_groups_for_ability(
        definition,
        ability.controller,
        &ability.source,
        TargetOfferBindings {
            observation: super::query::TargetObservation::for_ability(
                definition,
                &ability.captured,
                query.active_flow().combat.as_ref(),
            ),
            variables: None,
            modes: None,
            choices: None,
            source_colors: None,
        },
    );
    if target_groups_have_completion(&groups) {
        return Ok(Vec::new());
    }
    // CR 603.3d: a triggered ability with no legal target selection is removed
    // from the stack. Departure can invalidate targets after placement began.
    let batch = crate::state::propose_zone_changes(
        state,
        &crate::state::ZoneChangeContext {
            catalog: query.pack.catalog(),
            characteristic_rules: query.characteristic_rules,
        },
        &[crate::state::ZoneChangeRequest::retire(object)],
    )
    .map_err(|_| EngineFault::ZoneChange)?;
    Ok(vec![MagicEventKind::ZoneChanged(batch)])
}

pub(super) fn has_active_pass(state: &MagicState, pack: &CardPack) -> bool {
    pending_target(state, pack).is_some()
        || queue(state)
            .front()
            .is_some_and(|trigger| trigger.placement != TriggerPlacement::Waiting)
}

pub(super) fn has_pending(state: &MagicState, pack: &CardPack) -> bool {
    !queue(state).is_empty() || pending_target(state, pack).is_some()
}

/// Check the post-commit decision cursors while journal rollback is still available.
pub(super) fn validate_decision_capacity(state: &MagicState) -> Result<(), EngineFault> {
    state
        .next_transaction
        .0
        .checked_add(1)
        .and_then(|value| value.checked_mul(256))
        .and_then(|value| value.checked_add(255))
        .ok_or(EngineFault::DecisionIdOverflow)?;
    state
        .revision
        .0
        .checked_add(2)
        .ok_or(EngineFault::DecisionRevisionOverflow)?;
    Ok(())
}
