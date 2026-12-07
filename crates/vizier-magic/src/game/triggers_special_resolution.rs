//! Special trigger-resolution routing and effect inspection.

use vizier_core::ObjectId;

use super::super::evaluator::{DestroySelection, ProgramEffect};
use super::super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, StackAbilityState, TargetRef};

pub(super) fn begin_stack_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> Option<MagicOutcome> {
    if let Some(outcome) = super::each_player_damage_payment::resume_damage(engine, meta, object) {
        return Some(outcome);
    }
    if let Some(outcome) = super::super::delayed_free_cast::begin(engine, meta, object) {
        return Some(outcome);
    }
    if let Some(outcome) = super::super::linked_exile_mana::begin(engine, meta, object, ability) {
        return Some(outcome);
    }
    if let Some(outcome) = super::super::library_search::begin(engine, meta, object, ability) {
        return Some(outcome);
    }
    super::super::any_player_sacrifice_damage::begin_optional(engine, meta, object, ability)
}

pub(super) fn destroys_object(
    effect: &ProgramEffect,
    object: ObjectId,
    regeneration_allowed: bool,
) -> bool {
    let ProgramEffect::Destroy {
        selection,
        regeneration_allowed: repeated_regeneration,
    } = effect
    else {
        return false;
    };
    if *repeated_regeneration != regeneration_allowed {
        return false;
    }
    match selection {
        DestroySelection::Target(TargetRef::Object(target)) => *target == object,
        DestroySelection::Target(TargetRef::Player(_) | TargetRef::Team(_)) => false,
        DestroySelection::Objects(objects) => objects.contains(&ObjectReference::Live(object)),
    }
}

pub(super) fn resolve_casting(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    match effects {
        [ProgramEffect::ResolveCascade] => Some(super::super::cascade::resolve(
            engine, meta, object, ability,
        )),
        [ProgramEffect::ResolveDiscover { player, limit }]
            if *player == ability.controller && *limit >= 0 =>
        {
            Some(super::super::cascade::resolve(
                engine, meta, object, ability,
            ))
        }
        [ProgramEffect::MiracleCastInstruction] => Some(super::super::miracle::resolve(
            engine, meta, object, ability,
        )),
        [ProgramEffect::ResolveMadness] => Some(super::super::madness::resolve(
            engine, meta, object, ability,
        )),
        [ProgramEffect::ResolveRebound | ProgramEffect::CipherCastCopy] => {
            super::super::delayed_free_cast::begin(engine, meta, object)
        }
        _ => None,
    }
}
