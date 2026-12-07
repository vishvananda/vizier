use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectSpec, ZoneMoveDestination,
    semantic_tag::procedures::public_choice,
};
use vizier_content_magic::public_object_selection::{self, ChoiceActor, TargetedPrefix};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    match (spec.kind, spec.targets.len(), spec.effects.as_slice()) {
        (
            AbilityKind::Triggered,
            0,
            [
                EffectSpec::PublicObjectChoice {
                    selection, effect, ..
                },
            ],
        ) => Some(public_object_selection::program(
            selection,
            *effect,
            ProgramKind::TriggerResolution,
        )),
        (
            AbilityKind::Activated,
            0,
            [
                EffectSpec::PublicObjectChoice {
                    selection, effect, ..
                },
            ],
        ) => Some(public_object_selection::program(
            selection,
            *effect,
            ProgramKind::Resolution,
        )),
        (
            AbilityKind::Spell,
            1,
            [
                primary,
                EffectSpec::PublicObjectChoice {
                    selection, effect, ..
                },
            ],
        ) if spec.targets[0].minimum == 1 && spec.targets[0].maximum == 1 => {
            Some(public_object_selection::prefixed_program(
                targeted_prefix(primary)?,
                selection,
                *effect,
            ))
        }
        _ => None,
    }
}

pub(crate) fn targeted_prefix(effect: &EffectSpec) -> Option<TargetedPrefix> {
    match effect {
        EffectSpec::CounterTarget(crate::EffectRecipient::Target) => Some(TargetedPrefix::Counter),
        EffectSpec::Primitive(EffectPrimitive::MoveTarget(movement))
            if movement.destination == ZoneMoveDestination::OwnerHand
                && !movement.optional
                && movement.granted.is_none()
                && !movement.exile_on_departure =>
        {
            Some(TargetedPrefix::ReturnToOwnerHand)
        }
        _ => None,
    }
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, spec: &EffectSpec) -> bool {
    let EffectSpec::PublicObjectChoice {
        actor,
        selection,
        effect,
    } = spec
    else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::procedures::EFFECT_PUBLIC_OBJECT_MOVE,
    );
    let program =
        public_object_selection::program(selection, *effect, ProgramKind::TriggerResolution);
    vizier_rules::program_hash::hash_operations(hash, &program.operations);
    match actor {
        ChoiceActor::Controller => {}
        ChoiceActor::ActivePlayer => hash.tag(public_choice::ACTIVE_PLAYER),
        ChoiceActor::SpellCaster => hash.tag(public_choice::SPELL_CASTER),
        ChoiceActor::DefendingPlayer => hash.tag(public_choice::DEFENDING_PLAYER),
        ChoiceActor::BattlefieldEntryActor => hash.tag(public_choice::BATTLEFIELD_ENTRY_ACTOR),
    }
    true
}
