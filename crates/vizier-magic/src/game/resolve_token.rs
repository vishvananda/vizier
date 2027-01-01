//! Token-resolution planning shared by typed token effects.

use vizier_core::ObjectId;

use super::super::evaluator::ProgramEffect;
use super::{EngineFault, MagicEngine, ObjectReference, SpellResolutionPlan};

pub(super) fn plan(
    engine: &MagicEngine,
    spell_object: ObjectId,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    match effect {
        ProgramEffect::CreateToken { .. }
        | ProgramEffect::Embalm { .. }
        | ProgramEffect::CopyObjectTokens { .. }
        | ProgramEffect::CopyObjectWithBaseStats { .. }
        | ProgramEffect::CreateCopyToken { .. }
        | ProgramEffect::TokenCreationWithSourceAttachment { .. }
        | ProgramEffect::TokenCreationAttached { .. }
        | ProgramEffect::JobSelect { .. } => {
            let source = ObjectReference::Live(spell_object);
            let events = super::super::token_creation::plan_effect(
                engine,
                &source,
                effect,
                &plan.mutations,
            )?;
            super::super::token_creation::append_planned(&mut plan.mutations, effect, events);

            Ok(true)
        }
        _ => Ok(false),
    }
}
