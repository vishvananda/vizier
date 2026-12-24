//! A bounded public offer: sacrifice a matching set, take damage, or decline.
//!
//! This action owns the turn-order offer rather than attaching it to one card.
//! A zero-object answer chooses the damage branch; cancelling declines and
//! passes the optional offer to the next player.

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, ResolutionDecision, faulted, rejected};
use super::evaluator::{DestroySelection, ProgramEffect};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::triggers::conditional_stack_effects;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{
    DamageEvent, DamageRecipient, GameInt, MagicEventKind, ObjectReference, ObjectRole,
    RulesSource, StackAbilityState, VariableId, ZoneChangeRequest,
};

const PAYMENT_COMPLETED: VariableId = VariableId(u32::MAX - 12288);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Instruction {
    pub(super) source: ObjectReference,
    candidates: Vec<ObjectReference>,
    pub(super) count: u16,
    pub(super) damage: i64,
    pub(super) batch: Option<super::batch_optional_payments::Spec>,
}

pub(super) fn instruction(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Result<Option<Instruction>, EngineFault> {
    let program = engine
        .pack
        .catalog()
        .program(ability.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !super::program_action::contains(
        &program.operations,
        ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage,
    ) && !super::program_action::contains(
        &program.operations,
        ActionKind::BatchOptionalSacrificeOrDamage,
    ) {
        return Ok(None);
    }
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let effects = conditional_stack_effects(
        engine,
        ability,
        definition,
        true,
        None,
        &crate::state::StackChoices::default(),
    )?;
    let [
        ProgramEffect::AnyPlayerMaySacrificePermanentsOrTakeDamage {
            source,
            candidates,
            count,
            damage,
            batch,
        },
    ] = effects.as_slice()
    else {
        return Ok(None);
    };
    Ok(Some(Instruction {
        source: source.clone(),
        candidates: candidates.clone(),
        count: *count,
        damage: *damage,
        batch: *batch,
    }))
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: Instruction,
) -> MagicOutcome {
    if instruction.batch.is_some() {
        return super::batch_optional_payments::begin(engine, meta, object, &instruction);
    }
    let Some(player) = engine.active_player() else {
        return complete(engine, meta, object, &instruction, None, Vec::new());
    };
    offer(engine, meta, object, instruction, player)
}

pub(super) fn begin_optional(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> Option<MagicOutcome> {
    match instruction(engine, ability) {
        Ok(Some(instruction)) => Some(
            resume_damage(engine, meta, object, &instruction)
                .unwrap_or_else(|| begin(engine, meta, object, instruction)),
        ),
        Ok(None) => None,
        Err(error) => Some(faulted(error)),
    }
}

pub(super) fn is_pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(
            cursor.stage,
            InFlightStage::ObjectGroupChoice {
                kind: ObjectGroupChoiceKind::SacrificePermanents,
                ..
            }
        ) && matches!(cursor.subject, InFlightSubject::ResolutionAbility(object)
            if engine
                .state
                .objects()
                .get(object)
                .and_then(|state| match &state.role {
                    ObjectRole::StackAbility(ability) => instruction(engine, ability).ok().flatten(),
                    _ => None,
                })
                .is_some())
    })
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<ObjectGroupChoiceSpec> {
    let ability = engine.state.objects().get(object).and_then(|state| {
        let ObjectRole::StackAbility(ability) = &state.role else {
            return None;
        };
        Some(ability)
    })?;
    let instruction = instruction(engine, ability).ok()??;
    let player = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == InFlightSubject::ResolutionAbility(object))
        .map(|cursor| cursor.decision_player)
        .or_else(|| engine.active_player())?;
    let (chooser, choice) = current_choice_for(engine, object, &instruction, player)?;
    (chooser == player).then_some(choice)
}

fn current_choice_for(
    engine: &MagicEngine,
    object: ObjectId,
    instruction: &Instruction,
    player: PlayerId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    if !payment_completed(engine, object) {
        if instruction.batch.is_some() {
            let answers = engine.in_flight.as_ref().map_or(&[][..], |cursor| {
                cursor.batch_optional_payment_answers.as_slice()
            });
            let chooser =
                super::batch_optional_payments::next(engine, object, instruction, answers)
                    .ok()??;
            return Some((chooser, choice(engine, instruction, chooser)));
        }
        return engine
            .rules_query()
            .player_is_playing(player)
            .then(|| (player, choice(engine, instruction, player)));
    }
    let error = destruction(engine, instruction, &[]).err()?;
    let (player, candidates) =
        super::resolution_evaluation::destruction::offered(engine, error).ok()?;
    Some((player, replacement_group(candidates)))
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let (decision, revision, selected) = match &command {
        MagicCommand::ChooseObjectGroup {
            decision_id,
            decision_revision,
            objects,
        } => (*decision_id, *decision_revision, Some(objects.clone())),
        MagicCommand::DecisionCancellation {
            decision_id,
            decision_revision,
        } => (*decision_id, *decision_revision, None),
        _ => return faulted(EngineFault::DecisionRouting),
    };
    let (key, origin) = match engine.stored_resume(meta, &command) {
        Ok((key, stored)) => (key, stored.meta),
        Err(outcome) => return *outcome,
    };
    if let Err(error) = engine.validate_meta(meta) {
        return rejected(error);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let instruction = engine
        .state
        .objects()
        .get(object)
        .and_then(|state| match &state.role {
            ObjectRole::StackAbility(ability) => instruction(engine, ability).ok().flatten(),
            _ => None,
        });
    let Some(instruction) = instruction else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some((chooser, expected)) =
        current_choice_for(engine, object, &instruction, cursor.decision_player)
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if chooser != cursor.decision_player
        || !stage_matches(cursor, &expected)
        || !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision
        || cursor.decision_revision != revision
        || cursor.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let suspended = engine
        .in_flight
        .take()
        .expect("validated any-player sacrifice-or-damage choice");
    let outcome = if payment_completed(engine, object) {
        let Some([answer]) = selected.as_deref() else {
            engine.in_flight = Some(suspended);
            return rejected(CommandRejection::IllegalObjectDecision);
        };
        if !expected.candidates.contains(answer) {
            engine.in_flight = Some(suspended);
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        match destruction(engine, &instruction, &[*answer]) {
            Ok(destruction) => {
                let mut plan = BoundaryPlan::default();
                if let Some(mutation) = mark_payment(engine, object, false) {
                    plan.before.push(mutation);
                }
                commit(engine, meta, object, &instruction, plan, Some(destruction))
            }
            Err(super::umbra_armor::PlanError::Fault(error)) => faulted(error),
            Err(super::umbra_armor::PlanError::Choice { .. }) => {
                faulted(EngineFault::DecisionRouting)
            }
        }
    } else if instruction.batch.is_some() {
        super::batch_optional_payments::answer(
            engine,
            meta,
            object,
            &instruction,
            &suspended,
            selected,
        )
    } else if let Some(selected) = selected {
        if !selected.is_empty() && selected.len() != usize::from(instruction.count) {
            engine.in_flight = Some(suspended);
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        if suspended
            .clone()
            .select_object_group(selected.clone())
            .is_err()
        {
            engine.in_flight = Some(suspended);
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        complete(
            engine,
            meta,
            object,
            &instruction,
            Some(meta.player),
            selected,
        )
    } else {
        let Some(first) = engine.active_player() else {
            return complete(engine, meta, object, &instruction, None, Vec::new());
        };
        let next = engine.next_player(meta.player);
        if next == first {
            complete(engine, meta, object, &instruction, None, Vec::new())
        } else {
            offer(engine, origin, object, instruction, next)
        }
    };
    if outcome.refused() {
        engine.in_flight = Some(suspended);
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

fn offer(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: Instruction,
    player: PlayerId,
) -> MagicOutcome {
    if !engine.rules_query().player_is_playing(player) {
        let Some(first) = engine.active_player() else {
            return complete(engine, meta, object, &instruction, None, Vec::new());
        };
        let next = engine.next_player(player);
        return if next == first {
            complete(engine, meta, object, &instruction, None, Vec::new())
        } else {
            offer(engine, meta, object, instruction, next)
        };
    }
    let choice = choice(engine, &instruction, player);
    let cursor = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        player,
        InFlightSubject::ResolutionAbility(object),
        choice,
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_object_group_decision().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedObjectGroup,
    )
}

pub(super) fn choice(
    engine: &MagicEngine,
    instruction: &Instruction,
    player: PlayerId,
) -> ObjectGroupChoiceSpec {
    let mut candidates = instruction
        .candidates
        .iter()
        .filter_map(|candidate| match candidate {
            ObjectReference::Live(object)
                if engine.controller(*object) == Some(player)
                    && super::forbidden_change::can_sacrifice(engine.rules_query(), *object)
                    && engine.state.objects().get(*object).is_some_and(|state| {
                        matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                    }) =>
            {
                Some(*object)
            }
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates.dedup();
    if instruction.count == 0 {
        candidates.clear();
    }
    ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: 0,
        // Zero selects the damage branch.  A player who cannot sacrifice the
        // whole required set therefore has only that branch available.
        maximum: if candidates.len() >= usize::from(instruction.count) {
            u32::from(instruction.count)
        } else {
            0
        },
        ordered: false,
        candidates,
    }
}

fn stage_matches(cursor: &InFlightAction, expected: &ObjectGroupChoiceSpec) -> bool {
    matches!(
        &cursor.stage,
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } if *source == expected.source
            && *kind == expected.kind
            && *minimum == expected.minimum
            && *maximum == expected.maximum
            && *ordered == expected.ordered
            && super::object_choice::same_candidate_set(candidates, &expected.candidates)
    )
}

fn complete(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: &Instruction,
    damage_player: Option<PlayerId>,
    selected: Vec<ObjectId>,
) -> MagicOutcome {
    // A nonempty selection is the sacrifice branch.  Selecting nothing is
    // the damage branch; both accepted branches still destroy the source.
    let took_damage = damage_player.is_some() && selected.is_empty();
    let sacrificed = match selected
        .into_iter()
        .map(|object| super::forced_sacrifice::sacrifice_request(engine, object))
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(requests) => requests,
        Err(error) => return faulted(error),
    };
    let damage = if took_damage {
        let player = damage_player.expect("damage branch has a chosen player");
        match engine.damage_after_prevention(damage_proposal(engine, instruction, player)) {
            Ok(resolution) => resolution,
            Err(error) => return faulted(error),
        }
    } else {
        super::prevention::DamageResolution::Complete {
            damage: None,
            mutations: Vec::new(),
        }
    };
    finish(
        engine,
        meta,
        object,
        instruction,
        damage_player.is_some(),
        sacrificed,
        damage,
    )
}

fn damage_proposal(
    engine: &MagicEngine,
    instruction: &Instruction,
    payer: PlayerId,
) -> DamageEvent {
    super::trigger_damage::proposal(
        &instruction.source,
        vec![DamageRecipient::Player {
            game: engine.state.active_game_id(),
            player: payer,
            amount: GameInt::new(instruction.damage),
        }],
    )
}

pub(in crate::game) fn payment_damage_proposal(
    engine: &MagicEngine,
    object: ObjectId,
    payer: PlayerId,
) -> Result<Option<DamageEvent>, EngineFault> {
    let Some(ability) = engine.stack_ability(object) else {
        return Ok(None);
    };
    if !engine.rules_query().player_is_playing(payer)
        || engine.stack_objects().last() != Some(&object)
    {
        return Ok(None);
    }
    Ok(instruction(engine, ability)?
        .filter(|instruction| instruction.batch.is_none())
        .map(|instruction| damage_proposal(engine, &instruction, payer)))
}

pub(in crate::game) fn original_damage_payer(proposal: &DamageEvent) -> Option<PlayerId> {
    let [assignment] = proposal.assignments.as_slice() else {
        return None;
    };
    let [DamageRecipient::Player { player, .. }] = assignment.recipients.as_slice() else {
        return None;
    };
    Some(*player)
}

fn resume_damage(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: &Instruction,
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != InFlightSubject::ResolutionAbility(object) {
        return None;
    }
    let InFlightStage::DamageOrder { proposal, .. } = &cursor.stage else {
        return None;
    };
    if instruction.batch.is_some() {
        let answers = cursor.batch_optional_payment_answers.clone();
        return Some(super::batch_optional_payments::complete(
            engine,
            meta,
            object,
            instruction,
            &answers,
        ));
    }
    let Some(payer) = original_damage_payer(proposal) else {
        return Some(faulted(EngineFault::InvalidInFlightChoices));
    };
    let Ok(super::prevention::DamageResolution::Choice(expected)) = engine
        .rules_query()
        .damage_after_prevention(damage_proposal(engine, instruction, payer), &[])
    else {
        return Some(faulted(EngineFault::InvalidInFlightChoices));
    };
    if expected.proposal != *proposal {
        return Some(faulted(EngineFault::InvalidInFlightChoices));
    }
    Some(match engine.damage_after_prevention(proposal.clone()) {
        Ok(damage) => finish(engine, meta, object, instruction, true, Vec::new(), damage),
        Err(error) => faulted(error),
    })
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: &Instruction,
    accepted: bool,
    sacrificed: Vec<ZoneChangeRequest>,
    damage: super::prevention::DamageResolution,
) -> MagicOutcome {
    let (damage, mut mutations) = match damage {
        super::prevention::DamageResolution::Complete { damage, mutations } => (damage, mutations),
        super::prevention::DamageResolution::Choice(choice) => {
            return engine.suspend_damage_order(
                meta,
                InFlightSubject::ResolutionAbility(object),
                &choice,
            );
        }
    };
    mutations.extend(damage.map(MagicEventKind::DamageDealt));
    let mut plan = super::resolution_evaluation::resolution_prefix(engine, object);
    if !sacrificed.is_empty() {
        if instruction.batch.is_some() {
            // Determine damage and its replacements on the unmodified board.
            // Observe it while the simultaneously sacrificed sources are live.
            plan.middle_zone_change_batches.push(sacrificed);
        } else {
            plan.before_zone_change_batches.push(sacrificed);
        }
    }
    plan.middle = mutations;
    let source = RulesSource::Object(instruction.source.clone());
    let destruction = if accepted {
        let staged = match engine.preview_boundary_prefix(meta, source.clone(), plan.clone()) {
            Ok(staged) => staged,
            Err(error) => return faulted(error),
        };
        let result = engine.query_staged_state(staged, |view| {
            match paid_follow_up(view, object, instruction) {
                Ok(destruction) => Ok(Ok(destruction)),
                Err(error) => {
                    let (player, candidates) =
                        super::resolution_evaluation::destruction::offered(view, error)?;
                    let marker =
                        mark_payment(view, object, true).ok_or(EngineFault::StackObject)?;
                    Ok(Err((player, candidates, marker)))
                }
            }
        });
        match result {
            Ok(Ok(destruction)) => Some(destruction),
            Ok(Err((player, candidates, marker))) => {
                plan.post_middle.push(marker);
                let choice = replacement_group(candidates);
                let outcome = engine.commit_resolution_pause(
                    meta,
                    source,
                    plan,
                    ResolutionDecision {
                        subject: InFlightSubject::ResolutionAbility(object),
                        player,
                        stage: InFlightStage::ObjectGroupChoice {
                            source: choice.source,
                            kind: choice.kind,
                            minimum: choice.minimum,
                            maximum: choice.maximum,
                            ordered: choice.ordered,
                            candidates: choice.candidates,
                        },
                        mana_abilities: Vec::new(),
                        special_mana: Vec::new(),
                        evaluation: None,
                        answers: crate::game::command::ResolutionAnswers::default(),
                    },
                );
                return if matches!(outcome, MagicOutcome::Committed(_)) {
                    MagicOutcome::SuspendedObjectGroup(
                        engine
                            .pending_object_group_decision()
                            .expect("committed replacement decision"),
                    )
                } else {
                    outcome
                };
            }
            Err(error) => return faulted(error),
        }
    } else {
        None
    };
    commit(engine, meta, object, instruction, plan, destruction)
}

fn commit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: &Instruction,
    mut plan: BoundaryPlan,
    destruction: Option<super::resolve::DestructionPlan>,
) -> MagicOutcome {
    if let Some(destruction) = destruction {
        plan.post_middle.extend(destruction.mutations);
        if !destruction.requests.is_empty() {
            plan.zone_change_batches.push(destruction.requests);
        }
    }
    plan.zone_change_batches
        .push(vec![ZoneChangeRequest::retire(object)]);
    plan.after
        .push(super::resolve::stop_resolving(engine, object));
    engine.in_flight = None;
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(instruction.source.clone()),
        plan,
        engine.priority_starter(),
    )
}

fn paid_follow_up(
    engine: &MagicEngine,
    object: ObjectId,
    instruction: &Instruction,
) -> Result<super::resolve::DestructionPlan, super::umbra_armor::PlanError> {
    if !instruction
        .batch
        .is_some_and(|batch| batch.sacrifice_source)
    {
        return destruction(engine, instruction, &[]);
    }
    let controller = engine
        .stack_ability(object)
        .ok_or(EngineFault::StackObject)
        .map_err(super::umbra_armor::PlanError::Fault)?
        .controller;
    let requests = match instruction.source {
        ObjectReference::Live(source)
            if engine.state.objects().get(source).is_some_and(|state| {
                matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            }) && engine.controller(source) == Some(controller) =>
        {
            vec![
                super::forced_sacrifice::sacrifice_request(engine, source)
                    .map_err(super::umbra_armor::PlanError::Fault)?,
            ]
        }
        ObjectReference::Live(_) | ObjectReference::LastKnown(_) => Vec::new(),
    };
    Ok(super::resolve::DestructionPlan {
        mutations: Vec::new(),
        requests,
    })
}

fn destruction(
    engine: &MagicEngine,
    instruction: &Instruction,
    answers: &[ObjectId],
) -> Result<super::resolve::DestructionPlan, super::umbra_armor::PlanError> {
    super::resolution_evaluation::destruction::plan(
        engine,
        DestroySelection::Objects(vec![instruction.source.clone()]),
        true,
        answers,
    )
}

fn replacement_group(candidates: Vec<ObjectId>) -> ObjectGroupChoiceSpec {
    ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: 1,
        maximum: 1,
        ordered: false,
        candidates,
    }
}

fn payment_completed(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.rules_query().is_resolving_object(object)
        && engine.stack_ability(object).is_some_and(|ability| {
            ability.choices.variables.get(&PAYMENT_COMPLETED) == Some(&GameInt::new(1))
        })
}

fn mark_payment(engine: &MagicEngine, object: ObjectId, accepted: bool) -> Option<MagicEventKind> {
    let before = engine.stack_ability(object)?.choices.clone();
    let mut after = before.clone();
    if accepted {
        after.variables.insert(PAYMENT_COMPLETED, GameInt::new(1));
    } else {
        after.variables.remove(&PAYMENT_COMPLETED);
    }
    Some(MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before),
        after: Box::new(after),
    })
}
