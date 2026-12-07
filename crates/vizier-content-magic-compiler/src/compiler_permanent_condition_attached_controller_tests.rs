use crate::{
    AbilityAst, EffectCondition, EffectRecipient, EffectSpec, GrantedKeyword, PermanentType,
    StaticObjectRelation,
};

pub(crate) fn lonely_attached_creature_gains_intimidate_while_its_controller_has_no_other_creatures()
 {
    let compiled = crate::compiler_aura::compile_attached_fixture(
        "creature",
        "Enchanted creature has intimidate as long as its controller controls no other creatures.",
    );
    assert_eq!(compiled.syntax_form, "static.conditional_permanent_set");
    assert_eq!(
        compiled.mechanic_id,
        "continuous.conditional_static_modifier"
    );
    let AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
        panic!("static Aura effect");
    };
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::Not(inner),
            effect,
            otherwise: None,
        },
    ] = effects.as_slice()
    else {
        panic!("conditional keyword grant");
    };
    assert!(matches!(
        inner.as_ref(),
        EffectCondition::ObjectSetCountAtLeast { selector, count: 2 }
            if selector.controller == Some(EffectRecipient::AttachedObject)
                && selector.permanent_types == [PermanentType::Creature]
    ));
    assert!(matches!(
        effect.as_ref(),
        EffectSpec::StaticPowerToughness { selector, power: 0, toughness: 0, keyword: Some(GrantedKeyword::Intimidate) }
            if selector.object_relation == StaticObjectRelation::AttachedToSource
                && selector.permanent_types == [PermanentType::Creature]
    ));
}
