use super::query::RulesQuery;
use vizier_content_magic::ProgramId;

use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference,
    ReplacementEffect, RulesSource, TypedValue, UNTAP_NEXT_CONTROLLER_PREDICATE,
    UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE, UNTAP_STEP_RESTRICTION_CLASS,
    UNTAP_STEP_RESTRICTION_PREDICATE, UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE,
};

pub(super) struct CounterRestrictionRequest<'a> {
    pub source: &'a ObjectReference,
    pub controller: vizier_core::PlayerId,
    pub program: ProgramId,
    pub target: vizier_core::ObjectId,
    pub counter: i64,
    pub duration: vizier_rules::DurationKind,
}

pub(super) enum UntapDeadline {
    NextTargetControllerUntap,
    NextEffectControllerUntap,
    ProgramDuration(vizier_rules::DurationKind),
}

impl UntapDeadline {
    pub(super) fn for_target(duration: vizier_rules::DurationKind) -> Self {
        if duration == vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION {
            Self::NextTargetControllerUntap
        } else {
            Self::ProgramDuration(duration)
        }
    }

    pub(super) fn for_effect_controller(duration: vizier_rules::DurationKind) -> Self {
        if duration == vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION {
            Self::NextEffectControllerUntap
        } else {
            Self::ProgramDuration(duration)
        }
    }
}

pub(super) fn effect_event<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    program: ProgramId,
    target: vizier_core::ObjectId,
    deadline: UntapDeadline,
) -> MagicEventKind {
    let engine = engine.into();
    let (duration, predicate) = match deadline {
        UntapDeadline::NextTargetControllerUntap => (
            Duration::WhileSource(ObjectReference::Live(target)),
            UNTAP_NEXT_CONTROLLER_PREDICATE,
        ),
        UntapDeadline::NextEffectControllerUntap => (
            Duration::WhileSource(ObjectReference::Live(target)),
            UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE,
        ),
        // "For as long as you control" ends when control of the source
        // changes, also if it comes back (rule 611.2b).
        UntapDeadline::ProgramDuration(duration) => (
            super::effect_creation::query_duration(engine, duration, source, controller),
            UNTAP_STEP_RESTRICTION_PREDICATE,
        ),
    };
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration,
        program,
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: vizier_rules::ProposalKind::TapState,
            predicate: Some(predicate),
            priority: UNTAP_STEP_RESTRICTION_CLASS,
            remaining: None,
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    }))
}

/// Consume one-shot restrictions when their player's untap step takes place,
/// including when the target was already untapped or another rule kept it tapped.
pub(super) fn finish_controller_untap(
    query: RulesQuery<'_>,
    active: vizier_core::PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) {
    if query.magic_state().effects().is_empty() {
        return;
    }
    mutations.extend(query.effects().filter_map(|(effect, before)| {
        let (target, fixed_player) = before.next_untap_subject()?;
        let player = fixed_player.or_else(|| query.controller(target));
        (before.flow == Some(query.active_flow_id()) && player == Some(active)).then(|| {
            MagicEventKind::EffectRemoved {
                effect,
                before: Box::new(before.clone()),
            }
        })
    }));
}

pub(super) fn effect_event_while_counter<'a>(
    engine: impl Into<RulesQuery<'a>>,
    id: EffectId,
    request: CounterRestrictionRequest<'_>,
) -> MagicEventKind {
    let engine = engine.into();
    let CounterRestrictionRequest {
        source,
        controller,
        program,
        target,
        counter,
        duration,
    } = request;
    let duration = if duration == vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION {
        engine.controller(target).map_or_else(
            || super::effect_creation::effect_duration(engine, duration, source, controller),
            |player| crate::state::Duration::UntilNextStep {
                game: engine.address().game,
                flow: engine.active_flow_id(),
                player,
                step: crate::state::StepKind::Upkeep,
                created_during: engine.active_flow().turn.turn,
            },
        )
    } else {
        super::effect_creation::effect_duration(engine, duration, source, controller)
    };
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration,
        program,
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: vizier_rules::ProposalKind::TapState,
            predicate: Some(UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE),
            priority: UNTAP_STEP_RESTRICTION_CLASS,
            remaining: None,
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(target)),
            TypedValue::Integer(vizier_core::CheckedI64::new(counter)),
        ],
    }))
}

pub(super) fn expire_counter_bound(
    state: &crate::state::MagicState,
    effect: &EffectState,
    removals: &mut Vec<MagicEventKind>,
) -> Result<(), super::EngineFault> {
    use super::EngineFault;
    let EffectKind::Replacement(replacement) = &effect.kind else {
        return Err(EngineFault::Characteristics);
    };
    let [TypedValue::Object(target), TypedValue::Integer(counter)] = effect.captured.as_slice()
    else {
        return Err(EngineFault::Characteristics);
    };
    if replacement.predicate != Some(UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE) {
        return Err(EngineFault::Characteristics);
    }
    let kind =
        super::counter_kind_from_runtime_tag(counter.get()).ok_or(EngineFault::Characteristics)?;
    let holds = matches!(target, ObjectReference::Live(object) if state
        .objects()
        .get(*object)
        .and_then(|object| object.counters.get(&kind))
        .is_some_and(|count| count.get() > 0));
    if !holds || !crate::state::duration_active(state, &effect.duration) {
        removals.push(MagicEventKind::EffectRemoved {
            effect: effect.id,
            before: Box::new(effect.clone()),
        });
    }
    Ok(())
}
