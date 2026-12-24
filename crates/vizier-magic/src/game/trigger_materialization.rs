#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

pub(crate) fn enqueue_triggers(
    state: &MagicState,
    triggers: Vec<ObservedTrigger>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if triggers.is_empty() {
        return Ok(Vec::new());
    }
    let mut groups = BTreeMap::new();
    for trigger in triggers {
        if !crate::state::player_is_playing(state, trigger.address.game, trigger.controller) {
            continue;
        }
        groups
            .entry(trigger.address)
            .or_insert_with(Vec::new)
            .push(trigger);
    }
    let mut next_id = state.next_trigger.0;
    groups
        .into_iter()
        .filter_map(|(address, triggers)| {
            let Ok(context) = state.flow_context(address) else {
                return Some(Err(EngineFault::InvalidInFlightCursor));
            };
            if !matches!(
                context.instance().status,
                crate::state::GameInstanceStatus::Running
            ) {
                return None;
            }
            Some(enqueue_in_flow(context, triggers, &mut next_id))
        })
        .collect()
}

fn enqueue_in_flow(
    context: crate::state::FlowContext<'_>,
    triggers: Vec<ObservedTrigger>,
    next_id: &mut u64,
) -> Result<MagicEventKind, EngineFault> {
    let before = &context.flow().pending_triggers;
    if before.len().saturating_add(triggers.len()) > super::super::MAXIMUM_LIVE_ARENA_ENTRIES {
        return Err(EngineFault::Arena);
    }
    let mut after = before.clone();
    for trigger in triggers {
        let id = TriggerId(*next_id);
        *next_id = next_id.checked_add(1).ok_or(EngineFault::Arena)?;
        after.push_back(PendingTrigger {
            origin: crate::state::PendingTriggerOrigin::Card {
                ability: trigger.ability.id,
                program: resolution_program(&trigger.ability),
                source: trigger.source,
            },
            id,

            placement: crate::state::TriggerPlacement::Waiting,

            controller: trigger.controller,
            caused_by: trigger.caused_by,
            captured: trigger.captured,
        });
    }
    Ok(MagicEventKind::PendingTriggersChanged {
        game: context.address().game,
        flow: context.address().flow,
        before: before.clone(),
        after,
    })
}

pub(crate) fn trigger_object(
    state: &MagicState,
    query: crate::game::query::RulesQuery<'_>,
    id: ObjectId,
    observed: &PendingTrigger,
) -> ObjectState {
    if let crate::state::PendingTriggerOrigin::Inherent(kind) = observed.origin {
        return super::super::speed::stack_object(state, id, observed, kind);
    }
    let crate::state::PendingTriggerOrigin::Card {
        ability,
        program,
        source,
    } = &observed.origin
    else {
        unreachable!()
    };
    let instance = AbilityInstanceId((u64::from(id.generation) << 32) | u64::from(id.slot));
    super::super::stack_object::ability(
        state,
        id,
        StackAbilityState {
            is_copy: false,
            instance,
            owner: observed.controller,
            controller: observed.controller,
            kind: StackAbilityKind::Triggered {
                trigger: observed.id,
            },
            definition: *ability,
            source: source.clone(),
            captured: observed
                .captured
                .iter()
                .cloned()
                .chain(super::super::activation_announcement::trigger_color_words(
                    query, *ability, source,
                ))
                .collect(),
            program: *program,
            choices: StackChoices::default(),
            activation_cost: None,
            source_tap_epoch: None,
            source_control_epoch: super::super::effect_creation::source_control::announcement_epoch(
                query,
                *program,
                source,
                observed.controller,
            ),
            payment: PaymentRecord {
                payments: Vec::new(),
            },
            created_by: state.next_event,
        },
    )
}
