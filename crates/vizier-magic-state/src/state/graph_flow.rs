use super::{
    BTreeSet, ExecutionState, FlowAddress, FlowStatus, GameInstanceId, MAXIMUM_STATE_ITEMS,
    MagicState, PlayerId, PriorityState, StateValidationError, StepKind, strictly_unique,
    validate_choice_targets,
};

pub(in crate::state) fn validate_flows(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
) -> Result<(), StateValidationError> {
    let mut trigger_ids = BTreeSet::new();
    for (_, flow) in game.flows.iter() {
        validate_turn(state, game_id, game, &flow.turn)?;
        validate_priority(state, game, &flow.priority)?;
        if flow.influence.captured_at.0 > state.revision.0
            || flow
                .influence
                .players
                .iter()
                .any(|player| !game.players.contains_key(player))
            || flow
                .influence
                .teams
                .iter()
                .any(|team| !game.teams.contains_key(team))
        {
            return Err(StateValidationError::InvalidTurn);
        }
        match flow.status {
            FlowStatus::Runnable { ticket: 0 } => {
                return Err(StateValidationError::InvalidScheduledFlow);
            }
            FlowStatus::Complete { event } if event.0 > state.next_event.0 => {
                return Err(StateValidationError::InvalidGameStatus);
            }
            FlowStatus::Runnable { .. }
            | FlowStatus::AwaitingDecision { .. }
            | FlowStatus::SuspendedBySubgame { .. }
            | FlowStatus::Complete { .. } => {}
        }
        if flow.pending_triggers.len() > MAXIMUM_STATE_ITEMS {
            return Err(StateValidationError::InvalidTrigger);
        }
        validate_trigger_groups(game, flow)?;
        for trigger in &flow.pending_triggers {
            let origin_valid = match trigger.origin {
                super::super::PendingTriggerOrigin::Card { .. } => true,
                super::super::PendingTriggerOrigin::Inherent(kind) => {
                    match trigger.captured.as_slice() {
                        [] => !kind.requires_subject(),
                        [super::super::TypedValue::Object(_)] => kind.requires_subject(),
                        _ => false,
                    }
                }
            };
            if !origin_valid {
                return Err(StateValidationError::InvalidTrigger);
            }
            if !trigger_ids.insert(trigger.id)
                || trigger.id.0 == 0
                || trigger.id.0 >= state.next_trigger.0
                || !game.players.contains_key(&trigger.controller)
                || trigger.caused_by.0 > state.next_event.0
                || trigger.origin.source().is_some_and(|source| {
                    super::super::validate::validate_object_reference(state, game_id, source)
                        .is_err()
                })
                || super::super::validate::validate_typed_values(state, game_id, &trigger.captured)
                    .is_err()
            {
                return Err(StateValidationError::InvalidTrigger);
            }
        }
    }
    Ok(())
}

fn validate_trigger_groups(
    game: &super::super::GameInstanceState,
    flow: &super::super::GameFlowState,
) -> Result<(), StateValidationError> {
    use super::super::TriggerPlacement;
    let active = game
        .player_ring
        .iter()
        .position(|candidate| *candidate == flow.turn.player.id())
        .unwrap_or(0);
    let mut waiting = false;
    let mut prior_rank = None;
    let mut ready = false;
    let ordered_controller = flow.pending_triggers.front().map(|value| value.controller);
    for trigger in &flow.pending_triggers {
        if trigger.placement == TriggerPlacement::Waiting {
            waiting = true;
            continue;
        }
        let rank = game
            .player_ring
            .iter()
            .position(|player| *player == trigger.controller)
            .map(|index| (index + game.player_ring.len() - active) % game.player_ring.len())
            .ok_or(StateValidationError::InvalidTrigger)?;
        if waiting
            || prior_rank.is_some_and(|prior| prior > rank)
            || (trigger.placement == TriggerPlacement::Ordered
                && (ready || Some(trigger.controller) != ordered_controller))
        {
            return Err(StateValidationError::InvalidTrigger);
        }
        ready |= trigger.placement == TriggerPlacement::Ready;
        prior_rank = Some(rank);
    }
    Ok(())
}

pub(in crate::state) fn validate_turn(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    turn: &super::super::TurnMachineState,
) -> Result<(), StateValidationError> {
    if turn.turn.0 == 0
        || turn.ordinal == 0
        || turn.step_ordinal == 0
        || turn.started_at.0 > state.next_timestamp.0
        || turn
            .player_turn_starts
            .iter()
            .any(|(player, time)| !game.players.contains_key(player) || *time > turn.started_at)
        || turn.player_upkeep_starts.iter().any(|(player, time)| {
            !game.players.contains_key(player) || time.0 > state.next_timestamp.0
        })
        || turn
            .previous_player_upkeep_starts
            .iter()
            .any(|(player, previous)| {
                turn.player_upkeep_starts
                    .get(player)
                    .is_none_or(|last| previous > last)
            })
        || turn.player_turn_starts.get(&turn.player.id()) != Some(&turn.started_at)
        || !game.players.contains_key(&turn.normal_turn_player)
        || !game.players.contains_key(&turn.player.id())
        || (matches!(turn.player, super::super::TurnPlayer::Departed(_))
            && super::super::player_is_playing(state, game_id, turn.player.id()))
        || !step_matches_phase(turn.phase, turn.step)
        || turn.upcoming_turns_len() > MAXIMUM_STATE_ITEMS
        || turn
            .schedule()
            .is_some_and(|schedule| schedule.turns_after_next.len() > MAXIMUM_STATE_ITEMS)
        || turn.extra_phases_len() > MAXIMUM_STATE_ITEMS
        || turn.pending_skips_len() > MAXIMUM_STATE_ITEMS
        || turn.schedule().is_some_and(|schedule| {
            schedule
                .pending_skips
                .iter()
                .any(|(skip, count)| *count == 0 || !game.players.contains_key(&skip.player))
        })
        || !super::super::player_control::valid(turn, game)
    {
        return Err(StateValidationError::InvalidTurn);
    }
    if let Some(schedule) = turn.schedule() {
        for grant in schedule
            .upcoming_turns
            .iter()
            .chain(&schedule.turns_after_next)
        {
            if !game.players.contains_key(&grant.player)
                || grant.created_at.0 > state.next_timestamp.0
                || grant.source.as_ref().is_some_and(|source| {
                    super::super::validate::validate_object_reference(state, game_id, source)
                        .is_err()
                })
            {
                return Err(StateValidationError::InvalidTurn);
            }
        }
        for grant in &schedule.extra_phases {
            if grant.created_at.0 > state.next_timestamp.0
                || super::super::validate::validate_object_reference(state, game_id, &grant.source)
                    .is_err()
            {
                return Err(StateValidationError::InvalidTurn);
            }
        }
    }
    Ok(())
}

pub(in crate::state) const fn step_matches_phase(
    phase: super::super::PhaseKind,
    step: Option<StepKind>,
) -> bool {
    match phase {
        super::super::PhaseKind::Beginning => {
            matches!(
                step,
                Some(StepKind::Untap | StepKind::Upkeep | StepKind::Draw)
            )
        }
        super::super::PhaseKind::PrecombatMain | super::super::PhaseKind::PostcombatMain => {
            step.is_none()
        }
        super::super::PhaseKind::Combat => matches!(
            step,
            Some(
                StepKind::BeginningOfCombat
                    | StepKind::DeclareAttackers
                    | StepKind::DeclareBlockers
                    | StepKind::FirstStrikeCombatDamage
                    | StepKind::CombatDamage
                    | StepKind::EndOfCombat
            )
        ),
        super::super::PhaseKind::Ending => matches!(step, Some(StepKind::End | StepKind::Cleanup)),
    }
}

pub(in crate::state) fn validate_priority(
    state: &MagicState,
    game: &super::super::GameInstanceState,
    priority: &PriorityState,
) -> Result<(), StateValidationError> {
    if let PriorityState::TriggerPlacement { holder } = priority {
        return if game.players.contains_key(holder) {
            Ok(())
        } else {
            Err(StateValidationError::InvalidPriority)
        };
    }
    let PriorityState::Window {
        holder,
        started_with,
        passed,
        revision,
    } = priority
    else {
        return Ok(());
    };
    if revision.0 > state.revision.0.saturating_add(1)
        || !game.players.contains_key(holder)
        || !game.players.contains_key(started_with)
        || !strictly_unique(passed)
        || passed
            .iter()
            .any(|player| !game.players.contains_key(player))
    {
        Err(StateValidationError::InvalidPriority)
    } else {
        Ok(())
    }
}

pub(in crate::state) fn validate_execution(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
) -> Result<(), StateValidationError> {
    match &game.execution {
        ExecutionState::Ready => {
            if game
                .flows
                .iter()
                .any(|(_, flow)| matches!(flow.status, FlowStatus::AwaitingDecision { .. }))
            {
                return Err(StateValidationError::InvalidExecution);
            }
        }
        ExecutionState::Running { flow, transaction } => {
            validate_running_flow(state, game_id, game, *flow)?;
            validate_transaction(state, game_id, transaction)?;
        }
        execution @ ExecutionState::SuspendedBySubgame { .. } => {
            validate_subgame_execution(state, game_id, game, execution)?;
        }
        ExecutionState::AwaitingDecision {
            flow,
            transaction,
            decision,
            continuation,
        } => {
            let flow_state = game
                .flows
                .get(*flow)
                .ok_or(StateValidationError::InvalidExecution)?;
            if !matches!(
                flow_state.status,
                FlowStatus::AwaitingDecision { decision: id } if id == decision.id
            ) || state.scheduler.current
                == Some(FlowAddress {
                    game: game_id,
                    flow: *flow,
                })
                || decision.expected_revision != state.revision
                || !game.players.contains_key(&decision.subject)
                || !game.players.contains_key(&decision.authority)
                || !decision_authority_matches(game, decision.subject, decision.authority)
                || continuation.id.0 == 0
                || continuation.id.0 > state.next_transaction.0
                || continuation.semantic_work > MAXIMUM_STATE_ITEMS as u64
            {
                return Err(StateValidationError::InvalidExecution);
            }
            validate_transaction(state, game_id, transaction)?;
            super::super::validate::validate_typed_values(state, game_id, &decision.choices)
                .map_err(|_| StateValidationError::InvalidExecution)?;
            super::super::validate::validate_typed_values(state, game_id, &continuation.registers)
                .map_err(|_| StateValidationError::InvalidExecution)?;
            let mut live = BTreeSet::new();
            for object in &continuation.live_objects {
                if !live.insert(*object)
                    || state
                        .objects()
                        .get(*object)
                        .is_none_or(|object| object.game != game_id)
                {
                    return Err(StateValidationError::InvalidExecution);
                }
            }
            if continuation.choices.as_ref().is_some_and(|choices| {
                super::super::validate::validate_stack_choices(choices).is_err()
                    || validate_choice_targets(state, game_id, game, choices).is_err()
            }) {
                return Err(StateValidationError::InvalidExecution);
            }
        }
        ExecutionState::BoundaryWork { flow, .. } => {
            validate_running_flow(state, game_id, game, *flow)?;
        }
        ExecutionState::Faulted { flow, .. } => {
            if flow.is_some_and(|flow| game.flows.get(flow).is_none()) {
                return Err(StateValidationError::InvalidExecution);
            }
        }
    }
    Ok(())
}

fn validate_subgame_execution(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    execution: &ExecutionState,
) -> Result<(), StateValidationError> {
    let ExecutionState::SuspendedBySubgame {
        flow,
        child,
        source,
        controller,
        continuation,
        ..
    } = execution
    else {
        return Err(StateValidationError::InvalidExecution);
    };
    let address = FlowAddress {
        game: game_id,
        flow: *flow,
    };
    let parent = state
        .instances
        .get(*child)
        .and_then(|child| child.parent.as_ref());
    if game
        .flows
        .get(*flow)
        .is_none_or(|value| value.status != FlowStatus::SuspendedBySubgame { child: *child })
        || parent.is_none_or(|value| {
            value.game != game_id || value.flow != *flow || value.continuation != continuation.id
        })
        || state.scheduler.active == address
        || state.scheduler.current == Some(address)
        || state.scheduler.runnable.contains(&address)
        || !game.players.contains_key(controller)
        || continuation.id.0 == 0
        || continuation.id.0 > state.next_transaction.0
        || continuation.semantic_work > MAXIMUM_STATE_ITEMS as u64
        || continuation.frames.len() > MAXIMUM_STATE_ITEMS
        || continuation.registers.len() > MAXIMUM_STATE_ITEMS
        || continuation.live_objects.len() > MAXIMUM_STATE_ITEMS
    {
        return Err(StateValidationError::InvalidExecution);
    }
    super::super::validate::validate_object_reference(state, game_id, source)
        .map_err(|_| StateValidationError::InvalidExecution)?;
    super::super::validate::validate_typed_values(state, game_id, &continuation.registers)
        .map_err(|_| StateValidationError::InvalidExecution)?;
    let mut live = BTreeSet::new();
    for object in &continuation.live_objects {
        if !live.insert(*object)
            || state
                .objects()
                .get(*object)
                .is_none_or(|object| object.game != game_id)
        {
            return Err(StateValidationError::InvalidExecution);
        }
    }
    if continuation.choices.as_ref().is_some_and(|choices| {
        super::super::validate::validate_stack_choices(choices).is_err()
            || validate_choice_targets(state, game_id, game, choices).is_err()
    }) {
        return Err(StateValidationError::InvalidExecution);
    }
    Ok(())
}

pub(in crate::state) fn validate_running_flow(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    flow: super::super::FlowId,
) -> Result<(), StateValidationError> {
    if game
        .flows
        .get(flow)
        .is_none_or(|flow| !matches!(flow.status, FlowStatus::Runnable { .. }))
        || state.scheduler.current
            != Some(FlowAddress {
                game: game_id,
                flow,
            })
    {
        Err(StateValidationError::InvalidExecution)
    } else {
        Ok(())
    }
}

pub(in crate::state) fn validate_transaction(
    state: &MagicState,
    game_id: GameInstanceId,
    transaction: &super::super::TransactionState,
) -> Result<(), StateValidationError> {
    if transaction.id.0 >= state.next_transaction.0
        || transaction.base_revision.0 > state.revision.0
        || transaction.rng_checkpoint.algorithm() != state.rng.algorithm()
        || !strictly_unique(&transaction.staged_events)
        || transaction
            .staged_events
            .iter()
            .any(|event| event.0 > state.next_event.0)
        || transaction.consumed_replacements.iter().any(|effect| {
            state
                .effects()
                .get(*effect)
                .is_none_or(|value| value.game != game_id)
        })
    {
        return Err(StateValidationError::InvalidExecution);
    }
    for proposal in &transaction.proposals {
        super::super::validate::validate_rules_source(state, game_id, &proposal.source)
            .map_err(|_| StateValidationError::InvalidExecution)?;
        validate_event_proposal(state, game_id, &proposal.kind)?;
    }
    Ok(())
}

pub(in crate::state) fn validate_event_proposal(
    state: &MagicState,
    game_id: GameInstanceId,
    proposal: &super::super::EventProposalKind,
) -> Result<(), StateValidationError> {
    match proposal {
        super::super::EventProposalKind::Damage(value) => {
            validate_damage_proposal(state, game_id, value)
        }
        super::super::EventProposalKind::LifeChange {
            game,
            player,
            amount,
        } => validate_player_proposal(state, game_id, *game, *player, amount.get() != 0),
        super::super::EventProposalKind::ZoneChange(value) => {
            if value.game != game_id
                || super::super::validate_zone_change_batch(state, value).is_err()
            {
                Err(StateValidationError::InvalidExecution)
            } else {
                Ok(())
            }
        }
        super::super::EventProposalKind::DrawCards {
            game,
            player,
            count,
        } => validate_player_proposal(state, game_id, *game, *player, *count != 0),
        super::super::EventProposalKind::CounterChange {
            subject, amount, ..
        } => validate_counter_proposal(state, game_id, *subject, amount.get() != 0),
        super::super::EventProposalKind::CreateToken {
            game,
            controller,
            destination,
            count,
            ..
        } => {
            validate_player_proposal(state, game_id, *game, *controller, *count != 0)?;
            validate_proposal_location(state, *game, *destination)
        }
        super::super::EventProposalKind::Discard { object } => {
            let valid = state.objects().get(*object).is_some_and(|value| {
                value.game == game_id
                    && value.location.container.is_none()
                    && matches!(value.role, super::super::ObjectRole::ZoneCard)
                    && state
                        .instances
                        .get(game_id)
                        .and_then(|game| game.regions.get(value.location.region))
                        .is_some_and(|region| region.kind == super::super::ZoneKind::Hand)
            });
            if valid {
                Ok(())
            } else {
                Err(StateValidationError::InvalidExecution)
            }
        }
        super::super::EventProposalKind::TapState { object, tapped } => {
            let valid = state.objects().get(*object).is_some_and(|value| {
                value.game == game_id
                    && matches!(
                        &value.role,
                        super::super::ObjectRole::Permanent(permanent)
                            if !permanent.phased_out && permanent.tapped != *tapped
                    )
            });
            if valid {
                Ok(())
            } else {
                Err(StateValidationError::InvalidExecution)
            }
        }
    }
}

pub(in crate::state) fn validate_damage_proposal(
    state: &MagicState,
    game: GameInstanceId,
    damage: &super::super::DamageEvent,
) -> Result<(), StateValidationError> {
    if damage.assignments.is_empty() {
        return Err(StateValidationError::InvalidExecution);
    }
    for assignment in &damage.assignments {
        super::super::validate::validate_object_reference(state, game, &assignment.source)
            .map_err(|_| StateValidationError::InvalidExecution)?;
        if assignment.recipients.is_empty() || !assignment.infect_recipients_are_valid() {
            return Err(StateValidationError::InvalidExecution);
        }
        for recipient in &assignment.recipients {
            let valid = match *recipient {
                super::super::DamageRecipient::Player {
                    game: recipient_game,
                    player,
                    amount,
                } => {
                    recipient_game == game
                        && amount.get() > 0
                        && state
                            .instances
                            .get(game)
                            .is_some_and(|instance| instance.players.contains_key(&player))
                }
                super::super::DamageRecipient::Object { object, amount } => {
                    amount.get() > 0
                        && state
                            .objects()
                            .get(object)
                            .is_some_and(|value| value.game == game)
                }
            };
            if !valid {
                return Err(StateValidationError::InvalidExecution);
            }
        }
    }
    Ok(())
}

pub(in crate::state) fn validate_player_proposal(
    state: &MagicState,
    expected_game: GameInstanceId,
    game: GameInstanceId,
    player: PlayerId,
    meaningful: bool,
) -> Result<(), StateValidationError> {
    if meaningful
        && game == expected_game
        && state
            .instances
            .get(game)
            .is_some_and(|instance| instance.players.contains_key(&player))
    {
        Ok(())
    } else {
        Err(StateValidationError::InvalidExecution)
    }
}

pub(in crate::state) fn validate_counter_proposal(
    state: &MagicState,
    game: GameInstanceId,
    subject: super::super::CounterSubject,
    meaningful: bool,
) -> Result<(), StateValidationError> {
    let valid = match subject {
        super::super::CounterSubject::Object(object) => state
            .objects()
            .get(object)
            .is_some_and(|value| value.game == game),
        super::super::CounterSubject::Player {
            game: subject_game,
            player,
        } => {
            subject_game == game
                && state
                    .instances
                    .get(game)
                    .is_some_and(|instance| instance.players.contains_key(&player))
        }
        super::super::CounterSubject::Team {
            game: subject_game,
            team,
        } => {
            subject_game == game
                && state
                    .instances
                    .get(game)
                    .is_some_and(|instance| instance.teams.contains_key(&team))
        }
    };
    if meaningful && valid {
        Ok(())
    } else {
        Err(StateValidationError::InvalidExecution)
    }
}

pub(in crate::state) fn validate_proposal_location(
    state: &MagicState,
    game: GameInstanceId,
    location: super::super::ObjectLocation,
) -> Result<(), StateValidationError> {
    let Some(region) = state
        .instances
        .get(game)
        .and_then(|instance| instance.regions.get(location.region))
    else {
        return Err(StateValidationError::InvalidExecution);
    };
    if location
        .container
        .is_some_and(|container| region.containers.get(container).is_none())
    {
        Err(StateValidationError::InvalidExecution)
    } else {
        Ok(())
    }
}

pub(in crate::state) fn decision_authority_matches(
    game: &super::super::GameInstanceState,
    subject: PlayerId,
    authority: PlayerId,
) -> bool {
    match game.decision_authority.get(&subject) {
        Some(super::super::DecisionAuthority::SelfControlled) => subject == authority,
        Some(super::super::DecisionAuthority::ControlledBy { player, .. }) => *player == authority,
        None => false,
    }
}
