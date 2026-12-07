use crate::{AbilityKind, AbilitySpec, EffectSpec, TargetSpecPredicate, ability_spec::one};
use vizier_rules::Program;

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let [EffectSpec::MillAllThenReturnEvenCreature { count }] = spec.effects.as_slice() {
        let trigger = spec.trigger.as_ref()?;
        if spec.kind != AbilityKind::Triggered
            || !spec.targets.is_empty()
            || trigger.event != crate::TriggerEventKind::ZoneChange
            || trigger.from_zone.is_some()
            || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
            || trigger.subject != crate::TriggerSubject::Source
        {
            return None;
        }
        return vizier_rules::milled_creature_action::program(*count);
    }
    (spec.kind == AbilityKind::Activated
        && spec.effects == [EffectSpec::MillUntilAndReanimate]
        && spec.targets == [one(TargetSpecPredicate::OpponentPlayer)])
    .then(vizier_content_magic::library_mill_walk::program)
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if let EffectSpec::MillAllThenReturnEvenCreature { count } = effect {
        crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::procedures::EFFECT_MILL_ALL_AND_CHOOSE_EVEN_CREATURE,
        );
        hash.u32(u32::from(*count));
        return true;
    }
    if *effect != EffectSpec::MillUntilAndReanimate {
        return false;
    }
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::procedures::EFFECT_MILL_UNTIL_AND_REANIMATE,
    );
    true
}
