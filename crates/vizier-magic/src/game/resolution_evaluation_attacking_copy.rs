//! Optional simultaneous token copies, their combat membership and delayed exile.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Step, context::Context};
use crate::game::command::{BoundaryPlan, faulted, rejected};
use crate::game::evaluator::{ProgramCapture, ProgramCaptureValue};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup, Target,
    TargetSelection,
};
use crate::state::{
    AttackOrigin, AttackerAssignment, AttackingCopyInstruction, BlockStatus, CauseRef, DefenderRef,
    EvaluationRequest, MagicEventKind, ObjectReference, ObjectRole, ProgramEvaluation,
    StackChoices,
};
use std::collections::BTreeSet;
use vizier_core::ObjectId;

fn instruction(cursor: &InFlightAction) -> Option<&AttackingCopyInstruction> {
    match cursor.evaluation.as_ref()?.requests.front()? {
        EvaluationRequest::AttackingCopies(request) => Some(request),
        EvaluationRequest::OutsideCard(_)
        | EvaluationRequest::Venture(_)
        | EvaluationRequest::ResourcePayment(_)
        | EvaluationRequest::DrawCast(_)
        | EvaluationRequest::Clash(_)
        | EvaluationRequest::Vote(_)
        | EvaluationRequest::Discover(_)
        | EvaluationRequest::EntryDevour(_)
        | EvaluationRequest::EntryInteger(_)
        | EvaluationRequest::RegionCardMove(_)
        | EvaluationRequest::BasicLandSearch(_)
        | EvaluationRequest::ManaPayment(_)
        | EvaluationRequest::CounterPayment(_)
        | EvaluationRequest::ValueChoice(_)
        | EvaluationRequest::AdjustExistingCounters(_)
        | EvaluationRequest::Draw(_)
        | EvaluationRequest::Discard(_)
        | EvaluationRequest::ConniveDiscard(_)
        | EvaluationRequest::ConniveCounter(_)
        | EvaluationRequest::ObjectSelection(_)
        | EvaluationRequest::Bidding(_)
        | EvaluationRequest::BoundedPlayerDraws(_)
        | EvaluationRequest::PublicLibraryPiles(_)
        | EvaluationRequest::CounterDistribution(_)
        | EvaluationRequest::StackCopy(_)
        | EvaluationRequest::Retarget(_)
        | EvaluationRequest::CounterChoice(_)
        | EvaluationRequest::SimultaneousSacrifice(_)
        | EvaluationRequest::PlayersObjectSelection(_)
        | EvaluationRequest::PhaseOutSubset(_)
        | EvaluationRequest::MiracleReveal { .. }
        | EvaluationRequest::LibraryTopChoice(_)
        | EvaluationRequest::Scry(_)
        | EvaluationRequest::CalledCoinSeries(_)
        | EvaluationRequest::LibraryMillWalk(_)
        | EvaluationRequest::ObjectCoinFlips(_)
        | EvaluationRequest::RandomHandLife(_)
        | EvaluationRequest::SourceChoice(_)
        | EvaluationRequest::Damage(_)
        | EvaluationRequest::CoordinatedLandSelection(_)
        | EvaluationRequest::PerformBlight(_)
        | EvaluationRequest::CloakSubset(_)
        | EvaluationRequest::Populate(_)
        | EvaluationRequest::Proliferate(_) => None,
    }
}

pub(in crate::game) fn current_context(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(Vec<PendingTargetGroup>, StackChoices)> {
    Some((
        groups(engine, instruction(cursor)?).ok()?,
        StackChoices::default(),
    ))
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !matches!(
        program.operations.as_slice(),
        [
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::OfferAttackingCopiesForOtherOpponents,
                ..
            },
            vizier_rules::Operation::Return
        ]
    ) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
    if chunk.complete || chunk.fizzled {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    evaluation.requests = super::request::evaluated_requests(&chunk.effects, context.controller())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    Ok(evaluation)
}

pub(in crate::game) fn public(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    instruction(cursor).is_some()
        && cursor.evaluation.as_ref().is_some_and(|retained| {
            rebuild(engine, cursor.subject.object())
                .is_ok_and(|fresh| super::same_read(engine, &fresh, retained))
        })
        && instruction(cursor).is_some_and(|request| validate(engine, cursor, request).is_ok())
}

pub(super) fn groups(
    engine: &MagicEngine,
    request: &AttackingCopyInstruction,
) -> Result<Vec<PendingTargetGroup>, EngineFault> {
    if !engine
        .active_game()
        .players
        .contains_key(&request.controller)
        || engine.pack.catalog().token(request.definition).is_none()
        || engine.pack.catalog().ability(request.ability).is_none()
        || engine
            .rules_query()
            .reference_object(&request.source)
            .is_none()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let opponents = engine.legal_defenders(request.controller);
    if opponents.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(opponents
        .into_iter()
        .filter(|player| *player != request.defending_player)
        .map(|player| {
            let legal_targets =
                crate::game::attack_defenders::choices(engine, request.controller, player)
                    .into_iter()
                    .filter_map(|defender| match defender {
                        DefenderRef::Player(player) => Some(Target::Player(player)),
                        DefenderRef::Planeswalker(ObjectReference::Live(object))
                        | DefenderRef::Battle(ObjectReference::Live(object)) => {
                            Some(Target::Object(object))
                        }
                        DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
                        | DefenderRef::Battle(ObjectReference::LastKnown(_)) => None,
                    })
                    .collect();
            PendingTargetGroup {
                id: player.0,
                minimum: 0,
                maximum: 1,
                ordered: false,
                allow_repeated: false,
                candidate_partitions: Vec::new(),
                relations: Vec::new(),
                legal_targets,
            }
        })
        .collect())
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &AttackingCopyInstruction,
) -> Result<(), EngineFault> {
    let expected = groups(engine, request)?;
    if cursor.decision_player != request.controller
        || expected.is_empty()
        || !matches!(&cursor.stage, InFlightStage::Targets { groups, choices } if MagicEngine::target_groups_match(groups, &expected) && *choices == StackChoices::default())
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &AttackingCopyInstruction,
) -> Result<Step, EngineFault> {
    let groups = groups(view, request)?;
    let decision = if groups.is_empty() {
        evaluation.requests.pop_front();
        None
    } else {
        Some((
            request.controller,
            InFlightStage::Targets {
                groups,
                choices: StackChoices::default(),
            },
        ))
    };
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn resume_pending(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    selections: Option<&[TargetSelection]>,
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    current_context(engine, cursor)?;
    let cursor = cursor.clone();
    Some(match selections {
        Some(selections) => resume(engine, meta, &cursor, selections),
        None => rejected(crate::game::CommandRejection::IllegalTargetDecision),
    })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    cursor: &InFlightAction,
    selections: &[TargetSelection],
) -> MagicOutcome {
    let result = (|| {
        let request = instruction(cursor).ok_or(EngineFault::InvalidInFlightCursor)?;
        let expected = groups(engine, request)?;
        let selected_ids = selections
            .iter()
            .map(|selection| selection.group_id)
            .collect::<BTreeSet<_>>();
        if selections.len() != expected.len() || selected_ids.len() != expected.len() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        for selection in selections {
            let group = expected
                .iter()
                .find(|group| group.id == selection.group_id)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            if !selection.divisions.is_empty()
                || selection.targets.len() > 1
                || selection
                    .targets
                    .iter()
                    .any(|target| !group.legal_targets.contains(target))
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        }
        plan(engine, cursor.subject.object(), request, selections)
    })();
    let plan = match result {
        Ok(plan) => plan,
        Err(EngineFault::InvalidInFlightChoices) => {
            return rejected(crate::game::CommandRejection::IllegalTargetDecision);
        }
        Err(error) => return faulted(error),
    };
    if engine.pack.runtime_index.has_first_token_rules() {
        let mut groups = Vec::new();
        for selection in selections {
            if let Some(target) = selection.targets.first() {
                let id = match target {
                    Target::Player(player) if player.0 == selection.group_id => None,
                    Target::Object(id) => Some(*id),
                    Target::Player(_) => return faulted(EngineFault::InvalidInFlightChoices),
                };
                groups.push((selection.group_id, id));
            }
        }
        if let Some(outcome) = super::token_order::pause(engine, meta, &plan, None, &groups) {
            return outcome;
        }
    }
    let mut evaluation = cursor
        .evaluation
        .clone()
        .expect("validated copy instruction");
    evaluation.requests.pop_front();
    engine.in_flight = Some(cursor.clone());
    super::run(
        engine,
        meta,
        cursor.subject.object(),
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    )
}

fn plan(
    engine: &MagicEngine,
    stack: ObjectId,
    request: &AttackingCopyInstruction,
    selections: &[TargetSelection],
) -> Result<BoundaryPlan, EngineFault> {
    let context = Context::load(engine.rules_query(), stack)?;
    let mut plan = super::resolution_prefix(engine, stack);
    let before = engine.active_flow().combat.clone();
    let mut after = before.clone();
    let mut captures = Vec::new();
    for selection in selections {
        let Some(target) = selection.targets.first() else {
            continue;
        };
        let mut copies = crate::game::token_creation::plan_copy_reference_after(
            engine,
            &request.source,
            request.controller,
            request.definition,
            &request.source,
            &plan.before,
        )?;
        // A count rule can give several tokens for one creation.
        for event in &mut copies {
            let MagicEventKind::ObjectCreated { object, .. } = event else {
                return Err(EngineFault::Arena);
            };
            let ObjectRole::Permanent(permanent) = &mut object.role else {
                return Err(EngineFault::Characteristics);
            };
            permanent.set_tapped(true, engine.state.next_timestamp);
            captures.push(ProgramCapture {
                tag: u16::try_from(captures.len())
                    .map_err(|_| EngineFault::InvalidResolutionEffect)?,
                value: ProgramCaptureValue::Object(ObjectReference::Live(object.id)),
            });
            // A token that a replacement put in place of the copy is no copy.
            let is_creature = engine
                .rules_query()
                .with_prospective_created_permanent(object, |query, id| {
                    crate::game::damage_interception_policy::is_creature(&query, id)
                })?;
            if let Some(after) = after.as_mut().filter(|_| is_creature) {
                after.had_attackers = true;
                let defender = match target {
                    Target::Player(player) => DefenderRef::Player(*player),
                    Target::Object(object) => crate::game::attack_defenders::permanent_defender(
                        engine.rules_query(),
                        *object,
                    ),
                };
                after.attackers.push(AttackerAssignment {
                    attacker: object.id,
                    controller: request.controller,
                    origin: AttackOrigin::PutAttacking,
                    declared_defender: defender.clone(),
                    current_defender: Some(defender),
                    defending_player: vizier_core::PlayerId(selection.group_id),
                    declared_at: engine.state.next_event,
                    block_status: BlockStatus::Unblocked,
                    band: None,
                    blockers_seen: BTreeSet::new(),
                });
                crate::game::ninjutsu::join_second_damage_step(after, object.id);
                let player = vizier_core::PlayerId(selection.group_id);
                if !after.defending_players.contains(&player) {
                    after.defending_players.push(player);
                }
            }
        }
        plan.before.extend(copies);
    }
    if captures.is_empty() {
        return Ok(plan);
    }
    if after != before {
        plan.before.push(MagicEventKind::CombatChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before,
            after,
        });
    }
    let id = engine
        .state
        .effects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?[0];
    plan.before.push(crate::game::schedule::program_event(
        engine,
        id,
        crate::game::schedule::ScheduledProgramContext {
            source: request.source.clone(),
            controller: request.controller,
            provenance_program: context.program(),
        },
        request.ability,
        vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat),
        &captures,
    )?);
    Ok(plan)
}
