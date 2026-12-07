//! Printed hand selection is separate from the combat entry procedure it calls.
use crate::{
    AbilitySpec, EffectSpec, ResolutionObjectChoiceSpec, TargetSpecPredicate, TriggerPlayer,
};

pub(crate) fn choice(effects: &[EffectSpec]) -> Option<ResolutionObjectChoiceSpec> {
    let [EffectSpec::HandCreatureCombatEntry { subtypes }] = effects else {
        return None;
    };
    Some(ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Hand,
            card_types: vec![crate::PermanentType::Creature],
            required_supertypes: vec![],
            required_subtypes: subtypes.clone(),
        },
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: true,
    })
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == crate::AbilityKind::Triggered
        && spec.targets.is_empty()
        && choice(&spec.effects).is_some())
    .then(vizier_content_magic::chosen_attacking_program::program)
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::HandCreatureCombatEntry { subtypes } = effect else {
        return false;
    };
    hash.bytes(b"effect.put-chosen-hand-creature-tapped-attacking-v1");
    hash.u64(u64::try_from(subtypes.len()).expect("subtype count fits u64"));
    for subtype in subtypes {
        hash.bytes(subtype.as_bytes());
    }
    true
}
