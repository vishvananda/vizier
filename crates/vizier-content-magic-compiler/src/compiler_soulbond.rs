//! CR 702.95: one shared, non-targeting ETB pairing program.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, AbilityZone, EffectSpec, TriggerConditionSpec,
    TriggerControllerScope, TriggerSubject,
};
use vizier_rules::Program;

pub(super) fn pairing_trigger() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::compiler_triggers::source_death_trigger_ast(EffectSpec::Soulbond);
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        unreachable!()
    };
    trigger.from_zone = None;
    trigger.to_zone = Some(AbilityZone::Battlefield);
    trigger.subject = TriggerSubject::Any;
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.intervening_condition = Some(TriggerConditionSpec::SoulbondAvailable);
    (ast, "keyword.soulbond", "keyword.soulbond")
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered || spec.effects != [EffectSpec::Soulbond] {
        return None;
    }
    Some(vizier_content_magic::soulbond_program::program())
}

pub(super) fn resolution_choice() -> crate::ResolutionObjectChoiceSpec {
    crate::ResolutionObjectChoiceSpec {
        predicate: crate::TargetSpecPredicate::SourceControllerPermanentTypes(vec![
            crate::PermanentType::Creature,
        ]),
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: false,
    }
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if *effect != EffectSpec::Soulbond {
        return false;
    }
    hash.bytes(b"effect.soulbond-v1");
    true
}

#[cfg(test)]
#[path = "compiler_soulbond_tests.rs"]
pub(crate) mod tests;
