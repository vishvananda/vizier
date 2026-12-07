use super::evaluator::ProgramEffect;
use super::resolve::SpellResolutionPlan;
use super::{EngineFault, Target};
use crate::state::TargetRef;

pub(super) const fn target_ref(target: Target) -> TargetRef {
    match target {
        Target::Player(player) => TargetRef::Player(player),
        Target::Object(object) => TargetRef::Object(object),
    }
}

pub(super) fn plan_early_effect<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    let engine = engine.into();
    match effect {
        ProgramEffect::TapLandsControlledByTargetPlayer {
            target,
            mana_ability_only,
        } => {
            let TargetRef::Player(player) = target else {
                return Err(EngineFault::UnsupportedTeamTarget);
            };
            plan.mutations
                .extend(super::target_player_mana::tap_land_mutations(
                    engine,
                    *player,
                    *mana_ability_only,
                )?);
        }
        ProgramEffect::EmptyTargetPlayerManaPool { target } => {
            let TargetRef::Player(player) = target else {
                return Err(EngineFault::UnsupportedTeamTarget);
            };
            if let Some(mutation) =
                super::target_player_mana::empty_mana_pool_mutation(engine, *player)?
            {
                plan.mutations.push(mutation);
            }
        }
        ProgramEffect::ChooseTappedState { .. } => return Err(EngineFault::ProgramEvaluation),
        _ => return Ok(false),
    }
    Ok(true)
}
