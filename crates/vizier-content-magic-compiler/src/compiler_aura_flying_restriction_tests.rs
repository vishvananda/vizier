use crate::{AbilityAst, EffectSpec, GrantedKeyword, PermanentType, TargetSpecPredicate};

pub(crate) fn enchant_creature_without_flying_keeps_the_exclusion_in_the_typed_target() {
    let compiled = crate::compiler_aura::compile_enchant_fixture("Enchant creature without flying");
    let AbilityAst::SpellEffects(spell) = compiled.ast else {
        panic!("Aura target is a spell ability");
    };
    assert!(matches!(
        spell.targets.as_slice(),
        [target]
            if matches!(
                &target.predicate,
                TargetSpecPredicate::PermanentCharacteristics {
                    required_types,
                    excluded_keywords,
                    ..
                } if required_types == &[PermanentType::Creature]
                    && excluded_keywords == &[GrantedKeyword::Flying]
            )
    ));
    assert_eq!(spell.effects, [EffectSpec::AuraAttachment]);
}
