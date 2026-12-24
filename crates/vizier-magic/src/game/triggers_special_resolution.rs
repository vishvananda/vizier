//! Special trigger-resolution routing and effect inspection.

use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Capability};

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

/// Whether an ability with a condition can offer a choice of library cards as
/// it resolves. The condition is tested first (rule 603.4).
///
/// Work: one visit of the capabilities of one program.
pub(super) fn chooses_from_library(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    definition: &vizier_content_magic::AbilityDefinition,
) -> bool {
    let conditioned = definition.trigger.as_ref().is_some_and(|trigger| {
        trigger.intervening_condition.is_some() || trigger.condition_program.is_some()
    });
    if !conditioned {
        return false;
    }
    let program = super::selected_resolution_program(definition, ability, &ability.choices);
    super::super::resolution_object_choice::selects_from_library(definition)
        || engine
            .pack
            .verified_program(program)
            .is_some_and(|(program, _)| {
                [ActionKind::SearchRegion, ActionKind::InspectLibraryTop]
                    .into_iter()
                    .any(|action| {
                        program
                            .required_capabilities
                            .contains(&Capability::CoreAction(action))
                    })
            })
}

/// The resolution of an ability whose condition is false: it does nothing.
pub(super) fn resolve_without_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    definition: &vizier_content_magic::AbilityDefinition,
) -> MagicOutcome {
    engine.resolve_stack_ability_effects(
        meta,
        object,
        ability,
        definition,
        super::ResolutionContext {
            applies: false,
            program: None,
            finalize: true,
            choices: crate::state::StackChoices::default(),
            optional_destruction_choice: super::OptionalDestructionChoice::NoDecision,
            source_plan: super::super::payment::ManaSourcePaymentPlan::default(),
            payment_change: Vec::new(),
            progress_change: None,
            zone_change_requests: Vec::new(),
            payment_zone_changes: Vec::new(),
        },
    )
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
