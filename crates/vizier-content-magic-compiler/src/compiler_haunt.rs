//! CR 702.55. Keyword execution is independent of its printed payoff.
use crate::{AbilityAst, AbilitySpec, AbilityZone, EffectSpec, TriggerSubject};

pub(crate) fn haunt() -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast = crate::compiler_triggers::source_death_trigger_ast(EffectSpec::Haunt);
    let AbilityAst::TriggeredEffects {
        trigger,
        active_zones,
        targets,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.from_zone = None;
    *active_zones = vec![AbilityZone::Battlefield, AbilityZone::Stack];
    targets.push(crate::ability_spec::one(
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
    ));
    Some((ast, "keyword.haunt", "keyword.haunt"))
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == crate::AbilityKind::Triggered && spec.effects == [EffectSpec::Haunt])
        .then(vizier_content_magic::haunt_program::program)
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if *effect != EffectSpec::Haunt {
        return false;
    }
    hash.bytes(b"effect.haunt-v1");
    true
}

pub(crate) fn destruction_payoff(
    entry: bool,
    predicate: crate::TargetSpecPredicate,
    regeneration_allowed: bool,
) -> Option<Vec<(AbilityAst, &'static str, &'static str)>> {
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::DestroyObject {
            recipient: crate::EffectRecipient::Target,
            regeneration_allowed,
        }],
    );
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(crate::ability_spec::one(predicate));
    let mut abilities = Vec::new();
    if entry {
        abilities.push((
            ast.clone(),
            "trigger.haunt_entry_destroy",
            "haunt.entry_destroy",
        ));
    }
    let AbilityAst::TriggeredEffects {
        trigger,
        active_zones,
        ..
    } = &mut ast
    else {
        return None;
    };
    *active_zones = vec![AbilityZone::Exile];
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.to_zone = Some(AbilityZone::Graveyard);
    trigger.subject = TriggerSubject::Any;
    trigger.observation_condition = Some(crate::TriggerObservationCondition::HauntedCreatureDies);
    abilities.push((ast, "trigger.haunt_death_destroy", "haunt.death_destroy"));
    Some(abilities)
}

/// The linked creature's death repeats an ordered targeted destruction and token creation.
pub(crate) fn destruction_token_payoff(
    predicate: crate::TargetSpecPredicate,
    effect: EffectSpec,
) -> Option<Vec<(AbilityAst, &'static str, &'static str)>> {
    let mut abilities = destruction_payoff(false, predicate, true)?;
    let [(AbilityAst::TriggeredEffects { effects, .. }, syntax, mechanic)] =
        abilities.as_mut_slice()
    else {
        return None;
    };
    effects.push(effect);
    *syntax = "trigger.haunt_death_destroy_create_token";
    *mechanic = "haunt.death_destroy_create_token";
    Some(abilities)
}

/// A haunted permanent's death causes the chosen player to discard a card.
pub(crate) fn chosen_discard_payoff() -> Option<Vec<(AbilityAst, &'static str, &'static str)>> {
    let (mut ast, _, _) = crate::compiler_triggers::attached_death_discard::targeted_discard(1);
    let AbilityAst::TriggeredEffects {
        trigger,
        active_zones,
        ..
    } = &mut ast
    else {
        return None;
    };
    *active_zones = vec![AbilityZone::Exile];
    trigger.object_filter = None;
    trigger.subject = TriggerSubject::Any;
    trigger.observation_condition = Some(crate::TriggerObservationCondition::HauntedCreatureDies);
    Some(vec![(
        ast,
        "trigger.haunt_death_discard",
        "haunt.death_discard",
    )])
}

#[cfg(test)]
#[path = "compiler_haunt_tests.rs"]
pub(crate) mod tests;
