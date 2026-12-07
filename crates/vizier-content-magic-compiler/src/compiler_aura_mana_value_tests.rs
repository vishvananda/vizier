use crate::{
    AbilityAst, NumberExpr, PermanentType, TargetSpecComparison, TargetSpecNumericComparison,
    TargetSpecNumericValue, TargetSpecObjectRole, TargetSpecPredicate,
};

pub(crate) fn enchant_mana_value_cap_is_a_typed_permanent_target() {
    let compiled =
        crate::compiler_aura::compile_enchant_fixture("Enchant creature with mana value 2 or less");
    let AbilityAst::SpellEffects(spell) = compiled.ast else {
        panic!("Aura spell effects");
    };
    assert_eq!(compiled.syntax_form, "keyword.enchant_permanent_mana_value");
    assert_eq!(compiled.mechanic_id, "attachment.aura");
    assert_eq!(
        spell.targets[0].predicate,
        TargetSpecPredicate::ObjectNumericComparison(TargetSpecNumericComparison {
            role: TargetSpecObjectRole::Permanent,
            required_types: vec![PermanentType::Creature],
            value: TargetSpecNumericValue::ManaValue,
            comparison: TargetSpecComparison::LessThanOrEqual,
            operand: NumberExpr::Constant(2),
        })
    );
    assert_eq!(spell.effects, [crate::EffectSpec::AuraAttachment]);
}
