use crate::{EffectCondition, GrantedKeyword, PermanentType, StaticObjectRelation};

pub(crate) fn lonely_attached_creature_gains_intimidate_while_its_controller_has_no_other_creatures()
 {
    let compiled = crate::compiler_aura::compile_attached_fixture(
        "creature",
        "Enchanted creature has intimidate as long as its controller controls no other creatures.",
    );
    let Some(EffectCondition::Not(inner)) = &compiled.static_condition else {
        panic!("conditional keyword grant");
    };
    assert!(matches!(
        inner.as_ref(),
        EffectCondition::AttachedObjectControllerControlsAnother(PermanentType::Creature)
    ));
    let selector = compiled
        .static_selector
        .as_ref()
        .expect("attached selector");
    assert_eq!(
        selector.object_relation,
        StaticObjectRelation::AttachedToSource
    );
    assert_eq!(selector.permanent_types, [PermanentType::Creature]);
    assert_eq!(
        crate::decode_static_operation(&compiled.program),
        Ok(crate::StaticOperation::GrantSelectedKeyword(
            GrantedKeyword::Intimidate
        ))
    );
}
