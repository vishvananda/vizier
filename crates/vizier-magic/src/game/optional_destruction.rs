use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::evaluator::ProgramEffect;
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, ObjectRole, StackAbilityState, StackChoices};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Instruction {
    pub(super) player: PlayerId,
    pub(super) candidates: Vec<ObjectId>,
    pub(super) regeneration_allowed: bool,
    pub(super) optional: bool,
}

pub(super) fn instruction(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Result<Option<Instruction>, super::EngineFault> {
    let program = engine
        .pack
        .catalog()
        .program(ability.program)
        .ok_or(super::EngineFault::AbilityProgram)?;
    if !super::program_action::contains(&program.operations, ActionKind::ChooseAndDestroyOneObject)
    {
        return Ok(None);
    }
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(super::EngineFault::AbilityDefinition)?;
    let effects = super::triggers::conditional_stack_effects(
        engine,
        ability,
        definition,
        true,
        None,
        &StackChoices::default(),
    )?;
    let mut instructions = effects.iter().filter_map(|effect| match effect {
        ProgramEffect::ChooseAndDestroyOneObject {
            player,
            candidates,
            regeneration_allowed,
            optional,
        } => Some((*player, candidates, *regeneration_allowed, *optional)),
        _ => None,
    });
    let Some((player, candidates, regeneration_allowed, optional)) = instructions.next() else {
        return Ok(None);
    };
    if instructions.next().is_some() {
        return Err(super::EngineFault::ProgramEvaluation);
    }
    let mut candidates = candidates
        .iter()
        .filter_map(|candidate| {
            match candidate {
            ObjectReference::Live(object)
                if engine.state.objects().get(*object).is_some_and(|state| {
                    matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
                }) =>
            {
                None
            }
            ObjectReference::Live(object) => Some(Ok(*object)),
            ObjectReference::LastKnown(_) => Some(Err(super::EngineFault::ProgramEvaluation)),
        }
        })
        .collect::<Result<Vec<_>, _>>()?;
    candidates.sort_unstable();
    Ok(Some(Instruction {
        player,
        candidates,
        regeneration_allowed,
        optional,
    }))
}

pub(super) fn choice(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let instruction = instruction(engine, ability).ok()??;
    Some((instruction.player, instruction.candidates))
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    Some(choice(engine, engine.stack_ability(stack_object)?)?.1)
}

pub(super) fn current_optional(engine: &MagicEngine, stack_object: ObjectId) -> Option<bool> {
    let ability = engine
        .state
        .objects()
        .get(stack_object)
        .and_then(|object| match &object.role {
            ObjectRole::StackAbility(ability) => Some(ability),
            _ => None,
        })?;
    Some(instruction(engine, ability).ok()??.optional)
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    chosen: Option<ObjectId>,
) -> MagicOutcome {
    engine.resolve_stack_ability_optional_destruction(meta, stack_object, chosen)
}
