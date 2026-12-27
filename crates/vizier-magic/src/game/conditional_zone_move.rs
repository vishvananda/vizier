//! Planning for effects deferred until a proposed object reaches its region.

use crate::state::{EffectState, EvaluatedProposal, EvaluatedZoneMove};

use super::command::{ConditionalZoneMoveFollowup, ConditionalZoneMovePlan};
use super::evaluator::ProgramEffect;
use super::{EngineFault, MagicEngine};

fn plan(
    engine: &MagicEngine,
    arrivals: &[EffectState],
    movement: &EvaluatedZoneMove,
    effects: Vec<EvaluatedProposal>,
) -> Result<Option<ConditionalZoneMovePlan>, EngineFault> {
    let Some(request) = super::entry_effects::plan_move(engine.rules_query(), arrivals, movement)?
    else {
        return Ok(None);
    };
    let mut then = Vec::new();
    for effect in effects {
        match effect {
            EvaluatedProposal::Damage { .. }
            | EvaluatedProposal::DamageBatch { .. }
            | EvaluatedProposal::CounterChange { .. }
            | EvaluatedProposal::CounterChangeBatch { .. }
            | EvaluatedProposal::LifeChange { .. }
            | EvaluatedProposal::CreateToken(_)
            | EvaluatedProposal::CopyTokens(_)
            | EvaluatedProposal::LoseGame(_) => {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            EvaluatedProposal::ZoneMove(movement) => {
                if let Some(request) =
                    super::entry_effects::plan_move(engine.rules_query(), arrivals, &movement)?
                {
                    then.push(ConditionalZoneMoveFollowup::ZoneChanges(vec![request]));
                }
            }
            EvaluatedProposal::ZoneMoveBatch { moves } => {
                let requests =
                    super::entry_effects::plan_batch(engine.rules_query(), arrivals, moves)?;
                if !requests.is_empty() {
                    then.push(ConditionalZoneMoveFollowup::ZoneChanges(requests));
                }
            }
            EvaluatedProposal::Draw { player, count } => {
                then.push(ConditionalZoneMoveFollowup::Draw(
                    super::draw::DrawInstruction {
                        player,
                        count,
                        observation: None,
                    },
                ));
            }
        }
    }
    Ok(Some(ConditionalZoneMovePlan::Single { request, then }))
}

pub(super) fn plan_effect(
    engine: &MagicEngine,
    arrivals: &[EffectState],
    effect: &ProgramEffect,
) -> Result<Option<ConditionalZoneMovePlan>, EngineFault> {
    let ProgramEffect::ZoneMoveThen { movement, effects } = effect else {
        unreachable!("conditional zone-move effect dispatcher")
    };
    plan(engine, arrivals, movement, effects.clone())
}
