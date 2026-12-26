use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::ProposalKind;

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingComponentDecision,
};
use crate::state::{
    CardComponentId, EffectId, EffectKind, MagicEventKind, OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS,
    ObjectReference, ReplacementEffect, RulesSource, duration_active,
};

pub(super) enum Plan {
    Complete(Box<BoundaryPlan>),
    Choice {
        effect: EffectId,
        player: PlayerId,
        source: Option<ObjectId>,
        candidates: Vec<CardComponentId>,
    },
}

pub(super) fn plan(engine: &MagicEngine, mut plan: BoundaryPlan) -> Result<Plan, EngineFault> {
    let Some((effect, player, source)) = next_replacement(engine, &plan) else {
        return Ok(Plan::Complete(Box::new(plan)));
    };
    let candidates = candidates(engine, player)?;
    let selected = match candidates.as_slice() {
        [] => None,
        [only] => Some(*only),
        _ => match engine.in_flight.as_ref().map(|cursor| &cursor.stage) {
            Some(InFlightStage::ComponentChoice {
                candidates: expected,
                chosen,
                ..
            }) if expected == &candidates => {
                if chosen.is_none() {
                    return Ok(Plan::Choice {
                        effect,
                        player,
                        source,
                        candidates,
                    });
                }
                *chosen
            }
            Some(InFlightStage::ComponentChoice { .. }) => {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            _ => {
                return Ok(Plan::Choice {
                    effect,
                    player,
                    source,
                    candidates,
                });
            }
        },
    };
    apply_replacement(engine, &mut plan, effect, player, selected)?;
    super::skip_replacement::draw_proposals::note_taken(engine, &mut plan, player);
    Ok(Plan::Complete(Box::new(plan)))
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    effect: EffectId,
) -> Option<(PlayerId, Option<ObjectId>, Vec<CardComponentId>)> {
    let (player, source) = replacement(engine, effect)?;
    let candidates = candidates(engine, player).ok()?;
    (candidates.len() > 1).then_some((player, source, candidates))
}

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    effect: EffectId,
    player: PlayerId,
    source: Option<ObjectId>,
    candidates: Vec<CardComponentId>,
) -> MagicOutcome {
    let cursor = match InFlightAction::for_component_choice(
        &engine.state,
        meta,
        player,
        InFlightSubject::SpecialAction(effect),
        source,
        candidates.clone(),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    let pending = PendingComponentDecision {
        id: cursor.decision,
        player,
        authority: engine.decision_authority(player).unwrap_or(player),
        source,
        expected_revision: cursor.decision_revision,
        candidates,
    };
    engine.in_flight = Some(cursor);
    MagicOutcome::SuspendedComponent(pending)
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: &MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseComponent {
        decision_id,
        decision_revision,
        component,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let key = engine.resume_key(meta, command);
    let Some(stored) = engine.idempotency.get(&key).cloned() else {
        return rejected(CommandRejection::NoPendingCommand);
    };
    if stored.has_resume(meta, command) {
        return stored.outcome;
    }
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Some(effect) = super::resolution_evaluation::replacement_effect(engine, cursor) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some((player, source, candidates)) = current_choice(engine, effect) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let stage_matches = matches!(
        &cursor.stage,
        InFlightStage::ComponentChoice {
            source: expected_source,
            candidates: expected,
            chosen: None,
        } if *expected_source == source && *expected == candidates
    );
    if !stage_matches
        || player != meta.player
        || !cursor.matches_resume_meta(meta)
        || cursor.decision != *decision_id
        || cursor.decision_revision != *decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || super::resolution_evaluation::validate(engine, cursor).is_err()
        || !candidates.contains(component)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine.in_flight.take().expect("validated component choice");
    if let Err(error) = cursor.select_component(*component) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    let outcome = super::resolution_evaluation::resume_draw(engine, stored.meta)
        .unwrap_or_else(|| engine.execute(stored.meta, &stored.command));
    engine.record_resumed_outcome(key, meta, command.clone(), outcome)
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    if engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(
            cursor.stage,
            InFlightStage::ComponentChoice {
                chosen: Some(_),
                ..
            }
        )
    }) {
        engine.in_flight.take()
    } else {
        None
    }
}

fn next_replacement(
    engine: &MagicEngine,
    plan: &BoundaryPlan,
) -> Option<(EffectId, PlayerId, Option<ObjectId>)> {
    plan.draws
        .iter()
        .filter(|draw| draw.count > 0)
        .find_map(|draw| {
            engine.state.active_effects().find_map(|(effect, _)| {
                replacement(engine, effect)
                    .filter(|(player, _)| *player == draw.player)
                    .map(|(player, source)| (effect, player, source))
            })
        })
}

fn replacement(engine: &MagicEngine, effect: EffectId) -> Option<(PlayerId, Option<ObjectId>)> {
    let value = engine.state.effects().get(effect)?;
    let EffectKind::Replacement(ReplacementEffect {
        proposal_kind: ProposalKind::Draw,
        predicate: None,
        priority: OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS,
        remaining: Some(remaining),
    }) = &value.kind
    else {
        return None;
    };
    if *remaining <= CheckedI64::ZERO
        || !duration_active(&engine.state, &value.duration)
        || !engine
            .pack
            .catalog()
            .program(value.program)
            .is_some_and(vizier_content_magic::is_outside_game_card_draw_replacement)
    {
        return None;
    }
    let player = value.controller?;
    let source = match &value.source {
        RulesSource::Object(ObjectReference::Live(source)) => Some(*source),
        _ => None,
    };
    Some((player, source))
}

pub(in crate::game) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
) -> Result<Vec<CardComponentId>, EngineFault> {
    let mut components = engine
        .state
        .outside_game_components(engine.state.active_game_id(), player)
        .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    if let Some(domain) = engine.cost_query_regions.as_deref() {
        if !domain.matches(engine.match_id(), engine.state.active_flow_address()) {
            return Err(EngineFault::ProgramEvaluation);
        }
        if domain.outside_unobserved(player) != 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        components.retain(|component| !domain.excludes_outside(*component));
    }
    Ok(components)
}

fn apply_replacement(
    engine: &MagicEngine,
    plan: &mut BoundaryPlan,
    effect: EffectId,
    player: PlayerId,
    selected: Option<CardComponentId>,
) -> Result<(), EngineFault> {
    let before = engine
        .state
        .effects()
        .get(effect)
        .cloned()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let draw = plan
        .draws
        .iter_mut()
        .find(|draw| draw.player == player && draw.count > 0)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    draw.count = draw
        .count
        .checked_sub(1)
        .ok_or(EngineFault::DrawCountOverflow)?;
    plan.draws.retain(|draw| draw.count > 0);
    let mut events = vec![MagicEventKind::EffectRemoved {
        effect,
        before: Box::new(before),
    }];
    if let Some(component) = selected {
        super::outside_game_entry::append(engine, &mut events, player, component)?;
    }
    plan.before.splice(0..0, events);
    Ok(())
}
