use std::sync::LazyLock;

use vizier_core::{ObjectId, PlayerId};

use crate::state::{ObjectReference, ObjectRole, RulesSource, StackAbilityState};

use super::command::{BoundaryPlan, faulted};
use super::evaluator::RuntimeValue;
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, triggers};

#[path = "resolution_upkeep_opponent_control.rs"]
pub(super) mod upkeep;

static PROGRAM: LazyLock<vizier_rules::Program> =
    LazyLock::new(vizier_content_magic::opponent_control_program::program);

pub(super) fn supports(query: RulesQuery<'_>, ability: &StackAbilityState) -> bool {
    query
        .pack
        .verified_program(ability.program)
        .is_some_and(|(program, _)| program == &*PROGRAM)
}

pub(super) fn choice(
    query: RulesQuery<'_>,
    ability: &StackAbilityState,
) -> Option<(PlayerId, Vec<PlayerId>)> {
    let ObjectReference::Live(source) = ability.source else {
        return None;
    };
    if !matches!(&query.object(source)?.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        || !query.player_is_playing(ability.controller)
    {
        return None;
    }
    let candidates = query.resolution_opponents(ability.controller);
    (!candidates.is_empty()).then_some((ability.controller, candidates))
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> MagicOutcome {
    let Some((controller, opponents)) = choice(engine.rules_query(), ability) else {
        return finish(engine, meta, object, None);
    };
    engine.suspend_resolution_for_player_choice(meta, object, controller, &opponents)
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    opponent: Option<PlayerId>,
) -> MagicOutcome {
    let query = engine.rules_query();
    let Some(reference) = query.resolution_reference(object) else {
        return faulted(EngineFault::StackObject);
    };
    let prepared = match plan(engine, object, opponent) {
        Ok(plan) => plan,
        Err(error) => return faulted(error),
    };
    engine.in_flight = None;
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(reference),
        prepared,
        engine.priority_starter(),
    )
}

pub(super) fn plan(
    engine: &MagicEngine,
    object: ObjectId,
    opponent: Option<PlayerId>,
) -> Result<BoundaryPlan, EngineFault> {
    let query = engine.rules_query();
    let reference = query
        .resolution_reference(object)
        .ok_or(EngineFault::StackObject)?;
    let ability = query
        .resolution_ability(object)
        .ok_or(EngineFault::StackObject)?;
    let effects = if let Some(opponent) = opponent {
        let definition = query
            .pack
            .catalog()
            .ability(ability.definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        let (program, verification) = query
            .pack
            .verified_program(ability.program)
            .ok_or(EngineFault::AbilityProgram)?;
        triggers::evaluate_stack_program(
            query,
            &ability,
            definition,
            program,
            verification,
            vec![
                RuntimeValue::Object(ability.source.clone()),
                RuntimeValue::Ability(ability.definition),
                RuntimeValue::Player(opponent),
            ],
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?
    } else {
        Vec::new()
    };
    triggers::plan_evaluated_chunk(engine, &reference, &ability, effects, true)
}
