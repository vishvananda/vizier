//! Refresh a resolution choice after departure without repeating its paid costs.

use super::{
    BoundaryPlan, BoundaryPreparation, EngineFault, InFlightStage, InFlightSubject,
    MagicCommandMeta, MagicEngine, MagicEventKind, ResolutionNext, ResolutionPlan,
    staged_departure,
};
use crate::game::command::ResolutionDecision;
use crate::game::resolution_opponent_control::upkeep;
use vizier_content_magic::ResolutionSacrificeChooser;

pub(super) fn prepare(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Result<Option<ResolutionPlan>, EngineFault> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Ok(None);
    };
    if engine
        .rules_query()
        .resolution_ability(object)
        .is_some_and(|ability| upkeep::supports(engine.rules_query(), &ability))
    {
        return prepare_upkeep_control(engine, meta, departure, object);
    }
    let chosen_opponent = match &cursor.stage {
        InFlightStage::ObjectChoice { candidates, chosen }
            if chosen.is_empty()
                && engine
                    .current_resolution_sacrifice_candidates(object)
                    .as_ref()
                    == Some(candidates) =>
        {
            Some(cursor.decision_player)
        }
        InFlightStage::PlayerChoice {
            candidates,
            purpose: crate::game::in_flight::PlayerChoicePurpose::ResolutionOpponent,
        } if engine.current_resolution_opponent_choice(object)
            == Some((cursor.decision_player, candidates.clone())) =>
        {
            None
        }
        _ => return Ok(None),
    };
    let opponent_control = chosen_opponent.is_none()
        && engine
            .rules_query()
            .resolution_ability(object)
            .is_some_and(|ability| {
                crate::game::resolution_opponent_control::supports(engine.rules_query(), &ability)
            });
    let (source, mut prefix, staged) = staged_departure(engine, meta, departure, object)?;
    let continuation = engine.query_staged_state(staged, |query| {
        if opponent_control {
            return prepare_opponent_control(query, object);
        }
        let reference = query
            .active_flow()
            .stack
            .resolving
            .as_ref()
            .ok_or(EngineFault::StackObject)?;
        let ability = crate::game::triggers::resolving_ability(query, reference)
            .ok_or(EngineFault::StackObject)?;
        let sacrifice = query
            .pack
            .catalog()
            .ability(ability.definition)
            .and_then(|definition| definition.resolution_sacrifice.as_ref())
            .ok_or(EngineFault::AbilityDefinition)?;
        let candidates = query
            .resolution_sacrifice_candidates(&ability, sacrifice)
            .ok_or(EngineFault::TriggerPlayer)?;
        if candidates.is_empty() {
            let Some(plan) = query.unavailable_sacrifice_plan(reference)? else {
                return Ok(None);
            };
            let BoundaryPreparation::Ready(plan) = query.prepare_boundary_plan(plan)? else {
                return Ok(None);
            };
            return Ok(Some((
                *plan,
                ResolutionNext::Complete(query.priority_starter()),
            )));
        }
        let (player, stage) = match sacrifice.chooser {
            ResolutionSacrificeChooser::Controller => {
                let player = crate::game::triggers::resolution_trigger_player(
                    query,
                    &ability,
                    sacrifice.controller,
                )
                .ok_or(EngineFault::TriggerPlayer)?;
                (
                    player,
                    InFlightStage::ObjectChoice {
                        candidates,
                        chosen: Vec::new(),
                    },
                )
            }
            ResolutionSacrificeChooser::OpponentChosenByAbilityController => {
                let opponents = query.rules_query().resolution_opponents(ability.controller);
                if let Some(player) = chosen_opponent.filter(|player| opponents.contains(player)) {
                    (
                        player,
                        InFlightStage::ObjectChoice {
                            candidates,
                            chosen: Vec::new(),
                        },
                    )
                } else if let [player] = opponents.as_slice() {
                    (
                        *player,
                        InFlightStage::ObjectChoice {
                            candidates,
                            chosen: Vec::new(),
                        },
                    )
                } else if !opponents.is_empty() {
                    (
                        ability.controller,
                        InFlightStage::PlayerChoice {
                            candidates: opponents,
                            purpose:
                                crate::game::in_flight::PlayerChoicePurpose::ResolutionOpponent,
                        },
                    )
                } else {
                    return Ok(None);
                }
            }
        };
        if !crate::state::player_is_playing(&query.state, query.state.active_game_id(), player) {
            return Ok(None);
        }
        Ok(Some((
            BoundaryPlan::default(),
            resolution_decision(object, player, stage),
        )))
    })?;
    let Some((mut plan, next)) = continuation else {
        return Ok(None);
    };
    prefix.append(&mut plan.before);
    plan.before = prefix;
    Ok(Some(ResolutionPlan::boundary(source, plan, next)))
}

fn prepare_opponent_control(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
) -> Result<Option<(BoundaryPlan, ResolutionNext)>, EngineFault> {
    if let Some((player, candidates)) = engine.current_resolution_opponent_choice(object) {
        let stage = InFlightStage::PlayerChoice {
            candidates,
            purpose: crate::game::in_flight::PlayerChoicePurpose::ResolutionOpponent,
        };
        return Ok(Some((
            BoundaryPlan::default(),
            resolution_decision(object, player, stage),
        )));
    }
    let plan = crate::game::resolution_opponent_control::plan(engine, object, None)?;
    let BoundaryPreparation::Ready(plan) = engine.prepare_boundary_plan(plan)? else {
        return Ok(None);
    };
    Ok(Some((
        *plan,
        ResolutionNext::Complete(engine.priority_starter()),
    )))
}

fn prepare_upkeep_control(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    object: vizier_core::ObjectId,
) -> Result<Option<ResolutionPlan>, EngineFault> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let opponent = match &cursor.stage {
        InFlightStage::ObjectChoice { candidates, chosen }
            if chosen.is_empty()
                && upkeep::creature_choice(engine, object)
                    == Some((cursor.decision_player, candidates.clone())) =>
        {
            Some(cursor.decision_player)
        }
        InFlightStage::PlayerChoice {
            candidates,
            purpose: crate::game::in_flight::PlayerChoicePurpose::ResolutionOpponent,
        } if upkeep::opponent_choice(engine.rules_query(), object)
            == Some((cursor.decision_player, candidates.clone())) =>
        {
            None
        }
        _ => return Ok(None),
    };
    let (source, mut prefix, staged) = staged_departure(engine, meta, departure, object)?;
    let continuation = engine.query_staged_state(staged, |engine| {
        let (receipt, decision) = upkeep::next_choice(engine.rules_query(), object, opponent)?;
        if let Some(decision) = decision {
            let plan = BoundaryPlan {
                before: receipt.into_iter().collect(),
                ..BoundaryPlan::default()
            };
            return Ok(Some((plan, ResolutionNext::Decision(Box::new(decision)))));
        }
        let plan = upkeep::finish_plan(engine, object, None)?;
        let BoundaryPreparation::Ready(plan) = engine.prepare_boundary_plan(plan)? else {
            return Ok(None);
        };
        Ok(Some((
            *plan,
            ResolutionNext::Complete(engine.priority_starter()),
        )))
    })?;
    let Some((mut plan, next)) = continuation else {
        return Ok(None);
    };
    prefix.append(&mut plan.before);
    plan.before = prefix;
    Ok(Some(ResolutionPlan::boundary(source, plan, next)))
}

fn resolution_decision(
    object: vizier_core::ObjectId,
    player: vizier_core::PlayerId,
    stage: InFlightStage,
) -> ResolutionNext {
    ResolutionNext::Decision(Box::new(ResolutionDecision {
        subject: InFlightSubject::ResolutionAbility(object),
        player,
        stage,
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: crate::game::command::ResolutionAnswers::default(),
    }))
}
