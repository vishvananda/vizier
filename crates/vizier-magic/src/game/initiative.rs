//! Initiative's rule triggers and typed, source-less resolution programs.
use super::evaluator::{CoreActionEffect, EvaluationError, ProgramEffect, RuntimeValue};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, query::RulesQuery};
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::state::{
    CommittedEvent, InherentAbilityKind, InherentAbilityState, MagicEventKind, MagicState,
    ObjectReference, PendingTrigger, PendingTriggerOrigin, PlayerParticipation, StepKind,
    TriggerId, TriggerPlacement,
};
use vizier_content_magic::ProgramId;
use vizier_core::{EventSeq, ObjectId, PlayerId};

pub(super) fn program(
    query: RulesQuery<'_>,
    kind: InherentAbilityKind,
) -> Result<ProgramId, EngineFault> {
    let expected = match kind {
        InherentAbilityKind::TakeInitiative(_) => vizier_content_magic::initiative_program::take(),
        InherentAbilityKind::VentureIntoUndercity => {
            vizier_content_magic::initiative_program::venture()
        }
        InherentAbilityKind::IncreaseSpeed
        | InherentAbilityKind::MonarchDraw
        | InherentAbilityKind::MonarchTransfer
        | InherentAbilityKind::Radiation
        | InherentAbilityKind::Planeswalking => return Err(EngineFault::AbilityProgram),
    };
    query
        .pack
        .catalog()
        .programs
        .indexed()
        .find(|row| row.1 == &expected)
        .and_then(|(index, _)| u32::try_from(index).ok())
        .map(ProgramId::from_index)
        .ok_or(EngineFault::AbilityProgram)
}

pub(super) fn effect_player(ability: &InherentAbilityState) -> PlayerId {
    match ability.kind {
        InherentAbilityKind::TakeInitiative(player) => player,
        InherentAbilityKind::IncreaseSpeed
        | InherentAbilityKind::MonarchDraw
        | InherentAbilityKind::MonarchTransfer
        | InherentAbilityKind::VentureIntoUndercity
        | InherentAbilityKind::Radiation
        | InherentAbilityKind::Planeswalking => ability.controller,
    }
}

pub(super) fn evaluate_action(
    inputs: &[vizier_rules::Register],
    registers: &crate::state::EvaluationRegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, designation] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::TakeExclusiveDesignation,
        ));
    };
    if super::evaluator::int_value(registers, designation.index)? != 1 {
        return Err(EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::TakeExclusiveDesignation,
        ));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::TakeInitiative {
            player: super::evaluator::player_value(registers, player.index)?,
        },
    ));
    Ok(())
}

fn queue(
    state: &MagicState,
    controller: PlayerId,
    kind: InherentAbilityKind,
    caused_by: EventSeq,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let address = state.active_flow_address();
    let before = mutations
        .iter()
        .rev()
        .find_map(|e| match e {
            MagicEventKind::PendingTriggersChanged {
                game, flow, after, ..
            } if *game == address.game && *flow == address.flow => Some(after.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            state
                .active_flow_context()
                .expect("active flow")
                .flow()
                .pending_triggers
                .clone()
        });
    let next = before
        .iter()
        .map(|t| t.id.0)
        .max()
        .map_or(Ok(state.next_trigger.0), |id| {
            id.checked_add(1).ok_or(EngineFault::Arena)
        })?
        .max(state.next_trigger.0);
    let mut after = before.clone();
    after.push_back(PendingTrigger {
        id: TriggerId(next),
        origin: PendingTriggerOrigin::Inherent(kind),
        placement: TriggerPlacement::Waiting,
        controller,
        caused_by,
        captured: Vec::new(),
    });
    mutations.push(MagicEventKind::PendingTriggersChanged {
        game: address.game,
        flow: address.flow,
        before,
        after,
    });
    Ok(())
}

pub(super) fn plan_take(
    engine: &MagicEngine,
    player: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    plan_take_state(&engine.state, player, engine.state.next_event, mutations)
}

fn plan_take_state(
    state: &MagicState,
    player: PlayerId,
    caused_by: EventSeq,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if !state
        .active_instance()
        .players
        .get(&player)
        .is_some_and(|p| p.participation == PlayerParticipation::Playing)
    {
        return Ok(());
    }
    let plan = crate::state::initiative::plan_take(state, player)
        .map_err(|_| EngineFault::InvalidResolutionEffect)?;
    mutations.extend(plan.holder_changes);
    queue(
        state,
        plan.taken_by,
        InherentAbilityKind::VentureIntoUndercity,
        caused_by,
        mutations,
    )
}

pub(super) fn after_event(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &CommittedEvent,
    prior: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    // An instance can be retired before the scheduler selects its parent.
    // No initiative rule observes that transient instance-removal event.
    let Some(game) = state.instances.get(state.active_game_id()) else {
        return Ok(Vec::new());
    };
    if game
        .players
        .values()
        .all(|player| player.designations.is_empty())
    {
        return Ok(Vec::new());
    }
    let Some(holder) = crate::state::initiative::holder_in_game(game)
        .map_err(|_| EngineFault::InvalidResolutionEffect)?
    else {
        return Ok(Vec::new());
    };
    let query = RulesQuery::for_flow(state, state.active_flow_address(), pack, rules)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    let mut mutations = prior.to_vec();
    match &event.kind {
        MagicEventKind::TurnChanged {
            game,
            before,
            after,
            ..
        } if *game == state.active_game_id()
            && after.step == Some(StepKind::Upkeep)
            && (after.turn != before.turn || after.step_ordinal != before.step_ordinal)
            && after.player.id() == holder =>
        {
            queue(
                state,
                holder,
                InherentAbilityKind::VentureIntoUndercity,
                event.sequence,
                &mut mutations,
            )?;
        }
        MagicEventKind::DamageDealt(damage) => {
            let mut takers = std::collections::BTreeSet::new();
            for assignment in &damage.assignments {
                if !assignment.combat || !assignment.recipients.iter().any(|recipient| matches!(recipient, crate::state::DamageRecipient::Player {game, player, amount} if *game == state.active_game_id() && *player == holder && amount.get() > 0)) { continue; }
                let characteristics = match &assignment.source {
                    ObjectReference::Live(object) => query
                        .current_characteristics(*object)
                        .map_err(|_| EngineFault::Characteristics)?,
                    ObjectReference::LastKnown(id) => query
                        .last_known(*id)
                        .ok_or(EngineFault::Characteristics)?
                        .characteristics
                        .clone(),
                };
                if pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for("Creature")
                    .is_some_and(|id| characteristics.type_line.card_types.contains(&id))
                    && let Some(player) = characteristics.controller
                {
                    takers.insert(player);
                }
            }
            for player in takers {
                queue(
                    state,
                    holder,
                    InherentAbilityKind::TakeInitiative(player),
                    event.sequence,
                    &mut mutations,
                )?;
            }
        }
        MagicEventKind::ParticipationChanged {
            game,
            player,
            after,
            ..
        } if *game == state.active_game_id()
            && *player == holder
            && *after != PlayerParticipation::Playing =>
        {
            if let Some(next) = query.players_in_apnap_order().into_iter().next() {
                plan_take_state(state, next, event.sequence, &mut mutations)?;
            }
        }
        _ => {}
    }
    Ok(mutations.into_iter().skip(prior.len()).collect())
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &InherentAbilityState,
) -> MagicOutcome {
    let result = program(engine.rules_query(), ability.kind)
        .and_then(|program| new_evaluation(engine.rules_query(), ability, program));
    match result {
        Ok(evaluation) => super::resolution_evaluation::run(engine, meta, object, evaluation, None),
        Err(error) => super::command::faulted(error),
    }
}

pub(super) fn new_evaluation(
    query: RulesQuery<'_>,
    ability: &InherentAbilityState,
    id: ProgramId,
) -> Result<crate::state::ProgramEvaluation, EngineFault> {
    let (program, report) = query
        .pack
        .verified_program(id)
        .ok_or(EngineFault::AbilityProgram)?;
    Ok(crate::state::ProgramEvaluation {
        caller: None,
        program: id,
        splice_ordinal: None,
        mode_ordinal: None,
        completed_mode_credit: 0,
        clash_replenished_work: 0,
        completed_vote: None,
        entry_copy_answers: Vec::new(),
        awaits_discard_placement: false,
        continuation: crate::state::EvaluationContinuation::new(
            program,
            vec![RuntimeValue::Player(effect_player(ability))],
            report.register_count,
            report.worst_case_work,
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?,
        requests: std::collections::VecDeque::new(),
    })
}

pub(super) fn plan_chunk(
    view: &MagicEngine,
    object: ObjectId,
    effects: Vec<ProgramEffect>,
    finalize: bool,
) -> Result<super::command::BoundaryPlan, EngineFault> {
    let mut before = (!view.rules_query().is_resolving_object(object))
        .then(|| super::resolve::start_resolving(view, object))
        .into_iter()
        .collect::<Vec<_>>();
    for effect in effects {
        match effect {
            ProgramEffect::CoreAction(CoreActionEffect::TakeInitiative { player }) => {
                plan_take(view, player, &mut before)?;
            }
            _ => return Err(EngineFault::InvalidResolutionEffect),
        }
    }
    let mut after = Vec::new();
    if finalize {
        before.push(MagicEventKind::InherentAbilityRemoved {
            object: Box::new(
                view.rules_query()
                    .object(object)
                    .ok_or(EngineFault::StackObject)?
                    .clone(),
            ),
        });
        after.push(super::resolve::stop_resolving(view, object));
    }
    Ok(super::command::BoundaryPlan {
        before,
        after,
        ..Default::default()
    })
}
