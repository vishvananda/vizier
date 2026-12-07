use crate::{
    AbilityAst, EffectSpec, PermanentType, TargetSpecControllerRelation, TargetSpecOwnerRelation,
    TargetSpecPredicate,
};

pub(crate) fn enchant_nonbasic_land_reuses_the_typed_nonbasic_land_predicate() {
    let compiled = crate::compiler_aura::compile_enchant_fixture("Enchant nonbasic land");
    let AbilityAst::SpellEffects(spell) = compiled.ast else {
        panic!("Aura spell effects");
    };
    assert_eq!(compiled.syntax_form, "keyword.enchant_permanent_set");
    assert_eq!(compiled.mechanic_id, "attachment.aura");
    assert_eq!(spell.effects, [EffectSpec::AuraAttachment]);
    assert!(matches!(
        &spell.targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            excluded_supertypes,
            controller: TargetSpecControllerRelation::Any,
            owner: TargetSpecOwnerRelation::Any,
            ..
        } if required_types == &[PermanentType::Land]
            && excluded_supertypes == &["Basic"]
    ));
}
